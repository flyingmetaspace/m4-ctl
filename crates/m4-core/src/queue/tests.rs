//! Queue semantics proven against the mock transport: reply matching, stale
//! replies, error handling, notification separation and the blocked policy.

use super::*;
use m4_protocol::catalog::{GET_ANC_ENABLED, GET_ANC_MODES, SET_ANC_ENABLED};
use m4_transport::mock::MockTransport;

fn queue_with(mock: &MockTransport) -> GaiaQueue {
    GaiaQueue::new(Box::new(mock.clone()), CommandPolicy::production())
}

#[tokio::test]
async fn replies_are_matched_by_command() {
    let mock = MockTransport::new();
    mock.script(0x1A05, &[0x01]);
    let queue = queue_with(&mock);
    let reply = queue.send(&GET_ANC_ENABLED, &[]).await.unwrap();
    assert_eq!(reply.payload, vec![0x01]);
    assert_eq!(
        mock.sent()[0],
        m4_protocol::encode_frame(0x0495, GET_ANC_ENABLED.command, &[])
    );
}

#[tokio::test]
async fn a_stale_reply_cannot_acknowledge_a_later_command() {
    let mock = MockTransport::new();
    // A reply to a request that already timed out sits in the buffer.
    mock.inject(m4_transport::mock::spp_for_test(0x1B05, &[0x55]));
    let queue = queue_with(&mock);
    // The transport auto-acks this send with an empty payload; the stale
    // [0x55] must have been dropped by the pre-send drain.
    let reply = queue.send(&GET_ANC_ENABLED, &[]).await.unwrap();
    assert!(
        reply.payload.is_empty(),
        "stale reply leaked: {:?}",
        reply.payload
    );
}

#[tokio::test]
async fn device_errors_are_not_success() {
    let mock = MockTransport::new();
    mock.script_error(0x1A04, 0x02);
    let queue = queue_with(&mock);
    let result = queue.send(&SET_ANC_ENABLED, &[0x01]).await;
    assert!(matches!(result, Err(CoreError::DeviceRejected { .. })));
}

#[tokio::test]
async fn a_setter_with_a_payload_is_rejected() {
    let mock = MockTransport::new();
    mock.script(0x1A04, &[0x01]);
    let queue = queue_with(&mock);
    let result = queue.send(&SET_ANC_ENABLED, &[0x01]).await;
    assert!(matches!(result, Err(CoreError::MalformedReply(_))));
}

#[tokio::test]
async fn other_vendor_cannot_confirm() {
    let mock = MockTransport::new();
    mock.silent();
    mock.inject(m4_transport::mock::spp_for_test(0x1B05, &[0x01]));
    let queue = queue_with(&mock);
    let result = queue.send(&GET_ANC_ENABLED, &[]).await;
    assert!(matches!(result, Err(CoreError::Timeout)));
}

#[tokio::test]
async fn notifications_are_forwarded_and_never_acknowledge() {
    let mock = MockTransport::new();
    let queue = queue_with(&mock);
    let mut subscriber = queue.subscribe();
    // A notification arrives before the command is answered.
    mock.inject(m4_transport::mock::spp_for_test(0x1A85, &[0x01]));
    mock.script(0x1A04, &[]);
    let reply = queue.send(&SET_ANC_ENABLED, &[0x01]).await.unwrap();
    assert!(reply.payload.is_empty());
    assert!(matches!(
        subscriber.try_recv(),
        Ok(QueueEvent::Notification(_))
    ));
}

#[tokio::test]
async fn fixed_length_requests_are_validated_before_sending() {
    let mock = MockTransport::new();
    let queue = queue_with(&mock);
    let result = queue.send(&SET_ANC_ENABLED, &[0x01, 0x02]).await;
    assert!(matches!(result, Err(CoreError::BadRequest { .. })));
    assert!(mock.sent().is_empty(), "nothing must reach the device");
}

#[tokio::test]
async fn blocked_commands_never_reach_the_device() {
    let mock = MockTransport::new();
    let queue = queue_with(&mock);
    let result = queue.send(&m4_protocol::catalog::FACTORY_RESET, &[]).await;
    assert!(matches!(result, Err(CoreError::CommandNotAllowed(_))));
    assert!(mock.sent().is_empty());
}

#[tokio::test]
async fn modes_are_decoded_from_a_real_frame() {
    let mock = MockTransport::new();
    mock.script(0x1A01, &[0x01, 0x02, 0x02, 0x00, 0x03, 0x01]);
    let queue = queue_with(&mock);
    let reply = queue.send(&GET_ANC_MODES, &[]).await.unwrap();
    let modes = m4_protocol::codecs::anc::decode_modes(&reply.payload).unwrap();
    assert_eq!(modes.get(1), Some(2));
    assert_eq!(modes.get(3), Some(1));
}

#[tokio::test]
async fn a_dropped_channel_reports_dead() {
    let mock = MockTransport::new();
    let queue = queue_with(&mock);
    queue.transport().lock().await.connect().await.unwrap();
    assert!(queue.is_alive().await, "a freshly opened channel is alive");
    mock.drop_connection();
    assert!(!queue.is_alive().await, "a closed channel must be detected");
}

#[tokio::test]
async fn a_dropped_channel_fails_fast_instead_of_timing_out() {
    // The headset was switched off while the app held the session open. The
    // read must fail at once rather than sit out the 5 s reply timeout.
    let mock = MockTransport::new();
    let queue = queue_with(&mock);
    mock.drop_connection();

    let started = tokio::time::Instant::now();
    let result = queue.send(&GET_ANC_ENABLED, &[]).await;
    assert!(
        matches!(result, Err(CoreError::Transport(_))),
        "expected a transport error, got {result:?}"
    );
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "a dropped channel took {:?} to fail",
        started.elapsed()
    );
}
