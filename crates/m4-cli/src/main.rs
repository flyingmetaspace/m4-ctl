//! `m4ctl` — control a Sennheiser MOMENTUM 4 from the command line.

use m4_core::gate::FeatureGate;
use m4_core::presets::PresetStore;
use m4_core::protocol::codecs::anc::AntiWindMode;
use m4_core::protocol::codecs::{AudioPromptMode, BtCompatibilityMode, SoundMode};
use m4_core::queue::{CommandPolicy, GaiaQueue};
use m4_core::service::Service;
use m4_core::snapshot_json::{mode_name, SnapshotJson};
use m4_core::state::{HeadsetState, NoiseControlMode};
use m4_transport::{create_transport, discovery};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

const HELP: &str = "\
m4ctl — control a Sennheiser MOMENTUM 4 (unofficial, local)

  m4ctl status [--json]        show state; --json for scripts
  m4ctl peers [--json]         list paired devices
  m4ctl battery                just the battery percentage
  m4ctl mode transparency|anc|adaptive|off|toggle
                               noise control
  m4ctl strength 0..100        ANC strength (100 = strongest)
  m4ctl antiwind off|max|auto  anti-wind
  m4ctl soundmode eq|podcast|off
                               sound mode
  m4ctl eq 1.5,-2,0,3,0        set equalizer bands (dB)
  m4ctl presets                list EQ presets
  m4ctl preset NAME            apply an EQ preset
  m4ctl bass on|off            bass boost
  m4ctl onhead|smartpause|touch|autoanswer|comfortcall on|off
  m4ctl autooff never|15|30|60 auto power off
  m4ctl autopause on|off       pause music when transparency is active
  m4ctl prompts voice|tones|off
  m4ctl connect NAME           connect a paired device
  m4ctl rename NAME            rename the headset
  m4ctl btcompat audio|compat  Bluetooth compatibility mode

Exit codes: 0 executed, 1 error, 2 bad invocation.
";

struct Outcome {
    code: u8,
    text: String,
}

impl Outcome {
    fn ok(text: impl Into<String>) -> Self {
        Self {
            code: 0,
            text: text.into(),
        }
    }
    fn error(text: impl Into<String>) -> Self {
        Self {
            code: 1,
            text: text.into(),
        }
    }
    fn usage(text: impl Into<String>) -> Self {
        Self {
            code: 2,
            text: text.into(),
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match run(args).await {
        Ok(outcome) => outcome,
        Err(message) => Outcome::error(message),
    };
    if outcome.code == 0 {
        println!("{}", outcome.text);
    } else {
        eprintln!("{}", outcome.text);
    }
    ExitCode::from(outcome.code)
}

async fn run(args: Vec<String>) -> Result<Outcome, String> {
    if args.is_empty() || matches!(args[0].as_str(), "help" | "-h" | "--help") {
        return Ok(Outcome::usage(HELP));
    }
    let json = args.iter().any(|arg| arg == "--json");
    let words: Vec<&str> = args
        .iter()
        .filter(|arg| *arg != "--json")
        .map(String::as_str)
        .collect();
    let command = words[0].to_ascii_lowercase();
    let value = if words.len() > 1 {
        Some(words[1..].join(" "))
    } else {
        None
    };

    let service = connect().await?;
    let result = match command.as_str() {
        "status" => status(&service, json).await,
        "peers" => peers(&service, json).await,
        "battery" => battery(&service).await,
        "presets" => presets(&service).await,
        _ => match value {
            None => Err(format!("{command}: missing value (try `m4ctl help`)")),
            Some(value) => dispatch(&service, &command, &value).await,
        },
    };
    service.queue().close().await;
    result
}

async fn presets(_service: &Service) -> Result<Outcome, String> {
    let store = PresetStore::load(presets_path());
    let names: Vec<String> = store.all().into_iter().map(|preset| preset.name).collect();
    Ok(Outcome::ok(names.join(", ")))
}

async fn connect() -> Result<Service, String> {
    let device = discovery::pick_headphones(None)
        .await
        .map_err(|error| error.to_string())?
        .ok_or("no paired Sennheiser/MOMENTUM headset found")?;
    let mut transport = create_transport(&device.address);
    transport
        .connect()
        .await
        .map_err(|error| format!("connect {}: {error}", device.address))?;
    Ok(Service::new(Arc::new(GaiaQueue::new(
        transport,
        CommandPolicy::production(),
    ))))
}

async fn status(service: &Service, json: bool) -> Result<Outcome, String> {
    let snapshot = service.read_snapshot().await.map_err(|e| e.to_string())?;
    if json {
        return Ok(Outcome::ok(SnapshotJson::to_json(&snapshot)));
    }
    Ok(Outcome::ok(describe(&snapshot)))
}

async fn peers(service: &Service, json: bool) -> Result<Outcome, String> {
    let snapshot = service.read_snapshot().await.map_err(|e| e.to_string())?;
    let multipoint = snapshot
        .multipoint
        .ok_or("device list unavailable".to_string())?;
    if json {
        let payload = serde_json::json!({
            "peers": multipoint.devices.iter().map(|peer| serde_json::json!({
                "index": peer.index,
                "name": peer.name,
                "connected": peer.is_connected(),
                "is_this_pc": Some(peer.index) == multipoint.own_index,
            })).collect::<Vec<_>>(),
            "max_connections": multipoint.max_connections,
        });
        return Ok(Outcome::ok(payload.to_string()));
    }
    let mut text = String::new();
    for peer in &multipoint.devices {
        let own = if Some(peer.index) == multipoint.own_index {
            " (this PC)"
        } else {
            ""
        };
        let state = if peer.is_connected() {
            "connected"
        } else {
            "not connected"
        };
        text.push_str(&format!(
            "{}: {}{} - {}\n",
            peer.index, peer.name, own, state
        ));
    }
    Ok(Outcome::ok(text.trim_end().to_string()))
}

async fn battery(service: &Service) -> Result<Outcome, String> {
    let snapshot = service.read_snapshot().await.map_err(|e| e.to_string())?;
    match snapshot.battery_percent {
        Some(percent) => Ok(Outcome::ok(percent.to_string())),
        None => Err("battery unknown".to_string()),
    }
}

fn parse_switch(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "on" | "an" | "1" | "true" => Some(true),
        "off" | "aus" | "0" | "false" => Some(false),
        _ => None,
    }
}

async fn dispatch(service: &Service, command: &str, value: &str) -> Result<Outcome, String> {
    let gate = ensure_writable(service).await?;
    let _ = gate;
    let snapshot: HeadsetState = match command {
        "mode" => {
            let mode = match value.to_ascii_lowercase().as_str() {
                "transparency" | "transparenz" => NoiseControlMode::Transparency,
                "anc" | "custom" => NoiseControlMode::Custom,
                "adaptive" => NoiseControlMode::Adaptive,
                "off" | "aus" => NoiseControlMode::Off,
                "toggle" => {
                    let current = service.read_snapshot().await.map_err(|e| e.to_string())?;
                    let current = current.noise_control.map(|noise| noise.mode());
                    if current == Some(NoiseControlMode::Transparency) {
                        NoiseControlMode::Custom
                    } else {
                        NoiseControlMode::Transparency
                    }
                }
                _ => {
                    return Ok(Outcome::usage(
                        "mode: transparency, anc, adaptive, off or toggle",
                    ))
                }
            };
            service
                .set_noise_mode(mode)
                .await
                .map_err(|e| e.to_string())?
        }
        "strength" => {
            let strength: u8 = value.parse().map_err(|_| "strength must be 0..100")?;
            if strength > 100 {
                return Ok(Outcome::usage("strength must be 0..100"));
            }
            service
                .set_anc_strength(strength)
                .await
                .map_err(|e| e.to_string())?
        }
        "antiwind" => {
            let mode = match value.to_ascii_lowercase().as_str() {
                "off" | "aus" => AntiWindMode::Off,
                "max" | "maximum" => AntiWindMode::Maximum,
                "auto" | "automatisch" => AntiWindMode::Automatic,
                _ => return Ok(Outcome::usage("antiwind: off, max or auto")),
            };
            service
                .set_anti_wind(mode)
                .await
                .map_err(|e| e.to_string())?
        }
        "soundmode" => {
            let mode = match value.to_ascii_lowercase().as_str() {
                "eq" | "equalizer" => SoundMode::Equalizer,
                "podcast" => SoundMode::Podcast,
                "off" | "aus" | "neutral" => SoundMode::Off,
                _ => return Ok(Outcome::usage("soundmode: eq, podcast or off")),
            };
            service
                .set_sound_mode(mode)
                .await
                .map_err(|e| e.to_string())?
        }
        "eq" => {
            let gains: Vec<f32> = value
                .split(',')
                .map(|item| item.trim().parse::<f32>())
                .collect::<Result<_, _>>()
                .map_err(|_| "eq expects comma-separated dB values")?;
            service
                .set_eq_gains(&gains)
                .await
                .map_err(|e| e.to_string())?
        }
        "preset" => apply_preset(service, value).await?,
        "bass" => {
            let on = parse_switch(value).ok_or("bass expects on/off")?;
            service
                .set_bass_boost(on)
                .await
                .map_err(|e| e.to_string())?
        }
        "onhead" => behavior(service, BehaviorWord::OnHead, value).await?,
        "smartpause" => behavior(service, BehaviorWord::SmartPause, value).await?,
        "touch" => behavior(service, BehaviorWord::Touch, value).await?,
        "autoanswer" => behavior(service, BehaviorWord::AutoAnswer, value).await?,
        "comfortcall" => behavior(service, BehaviorWord::ComfortCall, value).await?,
        "autooff" => {
            let seconds = match value.to_ascii_lowercase().as_str() {
                "never" | "nie" | "0" => 0,
                "15" => 900,
                "30" => 1800,
                "60" => 3600,
                _ => return Ok(Outcome::usage("autooff: never, 15, 30 or 60")),
            };
            service
                .set_auto_power_off(seconds)
                .await
                .map_err(|e| e.to_string())?
        }
        "autopause" => {
            let on = parse_switch(value).ok_or("autopause expects on/off")?;
            service
                .set_auto_pause(on)
                .await
                .map_err(|e| e.to_string())?
        }
        "prompts" => {
            let mode = match value.to_ascii_lowercase().as_str() {
                "voice" | "stimme" => AudioPromptMode::TonesAndVoice,
                "tones" | "töne" => AudioPromptMode::TonesOnly,
                "off" | "aus" => AudioPromptMode::Off,
                _ => return Ok(Outcome::usage("prompts: voice, tones or off")),
            };
            service
                .set_prompt_mode(mode)
                .await
                .map_err(|e| e.to_string())?
        }
        "connect" => {
            let snapshot = service.read_snapshot().await.map_err(|e| e.to_string())?;
            let index = snapshot
                .multipoint
                .and_then(|multipoint| {
                    multipoint
                        .devices
                        .into_iter()
                        .find(|peer| peer.name.eq_ignore_ascii_case(value.trim()))
                        .map(|peer| peer.index)
                })
                .ok_or_else(|| format!("no paired device named {value}"))?;
            service
                .connect_peer(index)
                .await
                .map_err(|e| e.to_string())?
        }
        "rename" => service.rename(value).await.map_err(|e| e.to_string())?,
        "btcompat" => {
            let mode = match value.to_ascii_lowercase().as_str() {
                "audio" | "betteraudio" => BtCompatibilityMode::BetterAudio,
                "compat" | "compatibility" => BtCompatibilityMode::BetterCompatibility,
                _ => return Ok(Outcome::usage("btcompat: audio or compat")),
            };
            service
                .set_bt_compatibility(mode)
                .await
                .map_err(|e| e.to_string())?
        }
        other => {
            return Ok(Outcome::usage(format!(
                "unknown command: {other}\n\n{HELP}"
            )))
        }
    };
    Ok(Outcome::ok(describe(&snapshot)))
}

enum BehaviorWord {
    OnHead,
    SmartPause,
    Touch,
    AutoAnswer,
    ComfortCall,
}

async fn behavior(
    service: &Service,
    word: BehaviorWord,
    value: &str,
) -> Result<HeadsetState, String> {
    use m4_core::state::BehaviorSetting;
    let on = parse_switch(value).ok_or("expected on/off")?;
    let setting = match word {
        BehaviorWord::OnHead => BehaviorSetting::OnHeadDetection,
        BehaviorWord::SmartPause => BehaviorSetting::SmartPause,
        BehaviorWord::Touch => BehaviorSetting::TouchControl,
        BehaviorWord::AutoAnswer => BehaviorSetting::AutoAnswer,
        BehaviorWord::ComfortCall => BehaviorSetting::ComfortCall,
    };
    service
        .set_behavior(setting, on)
        .await
        .map_err(|error| error.to_string())
}

async fn apply_preset(service: &Service, name: &str) -> Result<HeadsetState, String> {
    let store = PresetStore::load(presets_path());
    let preset = store
        .find(name)
        .ok_or_else(|| format!("no preset named {name}"))?;
    service
        .set_eq_gains(&preset.gains_db())
        .await
        .map_err(|error| error.to_string())
}

fn presets_path() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Momentum4Control").join("presets.json")
}

async fn ensure_writable(service: &Service) -> Result<FeatureGate, String> {
    service
        .refresh_identity()
        .await
        .map_err(|error| format!("identify headset: {error}"))?;
    let gate = service.features();
    if !gate.writable() {
        return Err("unverified headset model or firmware is read-only".to_string());
    }
    Ok(gate)
}

fn describe(state: &HeadsetState) -> String {
    let mut text = String::new();
    let device = state
        .device
        .as_ref()
        .map(|device| format!(" ({} firmware {})", device.model_id, device.firmware))
        .unwrap_or_default();
    text.push_str(&format!("Connection:  {:?}{device}\n", state.connection));
    if let Some(name) = &state.device_name {
        text.push_str(&format!("Name:        {name}\n"));
    }
    if let Some(codec) = state.codec {
        text.push_str(&format!("Codec:       {}\n", codec.label()));
    }
    text.push_str(&format!(
        "Battery:     {}{}\n",
        state
            .battery_percent
            .map(|percent| format!("{percent} %"))
            .unwrap_or_else(|| "–".into()),
        if state.charging == Some(true) {
            " (charging)"
        } else {
            ""
        }
    ));
    if let Some(noise) = &state.noise_control {
        text.push_str(&format!(
            "Noise:       {} (level {}), anti-wind {}\n",
            mode_name(noise.mode()),
            noise.level,
            noise
                .anti_wind()
                .map(|value| value.to_string())
                .unwrap_or_else(|| "–".into())
        ));
    }
    if let Some(equalizer) = &state.equalizer {
        let gains: Vec<String> = equalizer
            .bands
            .iter()
            .map(|band| format!("{:+.1}", band.gain_db()))
            .collect();
        text.push_str(&format!(
            "Equalizer:   {} dB, bass boost {}, sound mode {:?}\n",
            gains.join(" "),
            if equalizer.bass_boost { "on" } else { "off" },
            equalizer.sound_mode
        ));
    }
    if let Some(behavior) = state.behavior {
        text.push_str(&format!(
            "Behavior:    on-head {}, smart pause {}, touch {}, auto-answer {}, comfort call {}\n",
            on_off(behavior.on_head_detection),
            on_off(behavior.smart_pause),
            on_off(behavior.touch_control),
            on_off(behavior.auto_answer),
            on_off(behavior.comfort_call),
        ));
    }
    if let Some(seconds) = state.auto_power_off_seconds {
        text.push_str(&format!(
            "Auto-off:    {}\n",
            if seconds == 0 {
                "never".to_string()
            } else {
                format!("after {} min", seconds / 60)
            }
        ));
    }
    text.trim_end().to_string()
}

fn on_off(value: bool) -> &'static str {
    if value {
        "on"
    } else {
        "off"
    }
}

#[allow(dead_code)]
async fn sleep_ms(millis: u64) {
    tokio::time::sleep(Duration::from_millis(millis)).await;
}
