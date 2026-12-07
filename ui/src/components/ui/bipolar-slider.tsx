import * as React from "react";
import * as SliderPrimitive from "@radix-ui/react-slider";
import { cn } from "@/lib/utils";

/**
 * Bipolar noise slider: 0 is the left end (full ANC), 50 the centre (neutral)
 * and 100 the right end (full transparency). The fill grows out from the
 * centre, and a hairline marks the zero point.
 *
 * `inactive` pins the thumb to the centre and greys the control out, for a
 * mode that chooses its own mix (Adaptive).
 */
const BipolarSlider = React.forwardRef<
  React.ElementRef<typeof SliderPrimitive.Root>,
  React.ComponentPropsWithoutRef<typeof SliderPrimitive.Root> & { inactive?: boolean }
>(({ className, value, inactive = false, ...props }, ref) => {
  const current = inactive ? 50 : Math.min(100, Math.max(0, value?.[0] ?? 50));
  const left = Math.min(current, 50);
  const width = Math.abs(current - 50);

  return (
    <SliderPrimitive.Root
      ref={ref}
      value={inactive ? [50] : value}
      className={cn("relative flex w-full touch-none select-none items-center", className)}
      {...props}
    >
      <SliderPrimitive.Track
        className={cn(
          "relative h-1.5 w-full grow overflow-hidden rounded-full",
          inactive ? "bg-secondary/50" : "bg-secondary",
        )}
      >
        {!inactive ? (
          <div
            className="absolute top-0 h-full bg-foreground transition-[left,width] duration-150 ease-out"
            style={{ left: `${left}%`, width: `${width}%` }}
          />
        ) : null}
      </SliderPrimitive.Track>
      <div
        className={cn(
          "pointer-events-none absolute left-1/2 top-1/2 h-3 w-px -translate-x-1/2 -translate-y-1/2",
          inactive ? "bg-muted-foreground/30" : "bg-foreground/45",
        )}
      />
      <SliderPrimitive.Thumb
        className={cn(
          "block h-4 w-4 rounded-full border-2 bg-background shadow-sm transition-transform duration-150 ease-out hover:scale-110 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/60 focus-visible:ring-offset-2 focus-visible:ring-offset-background active:scale-95 disabled:pointer-events-none disabled:opacity-50",
          inactive ? "border-muted-foreground/40" : "border-foreground",
        )}
      />
    </SliderPrimitive.Root>
  );
});
BipolarSlider.displayName = "BipolarSlider";

export { BipolarSlider };
