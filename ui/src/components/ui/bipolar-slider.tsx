import * as React from "react";
import * as SliderPrimitive from "@radix-ui/react-slider";
import { cn } from "@/lib/utils";

/**
 * Bipolar noise slider: 0 is the left end (full ANC), 50 the centre (neutral)
 * and 100 the right end (full transparency). The fill grows out from the
 * centre, and a hairline marks the zero point.
 */
const BipolarSlider = React.forwardRef<
  React.ElementRef<typeof SliderPrimitive.Root>,
  React.ComponentPropsWithoutRef<typeof SliderPrimitive.Root>
>(({ className, value, ...props }, ref) => {
  const current = Math.min(100, Math.max(0, value?.[0] ?? 50));
  const left = Math.min(current, 50);
  const width = Math.abs(current - 50);

  return (
    <SliderPrimitive.Root
      ref={ref}
      value={value}
      className={cn("relative flex w-full touch-none select-none items-center", className)}
      {...props}
    >
      <SliderPrimitive.Track className="relative h-1.5 w-full grow overflow-hidden rounded-full bg-secondary">
        <div
          className="absolute top-0 h-full bg-foreground transition-[left,width] duration-150 ease-out"
          style={{ left: `${left}%`, width: `${width}%` }}
        />
      </SliderPrimitive.Track>
      <div className="pointer-events-none absolute left-1/2 top-1/2 h-3 w-px -translate-x-1/2 -translate-y-1/2 bg-foreground/45" />
      <SliderPrimitive.Thumb className="block h-4 w-4 rounded-full border-2 border-foreground bg-background shadow-sm transition-transform duration-150 ease-out hover:scale-110 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/60 focus-visible:ring-offset-2 focus-visible:ring-offset-background active:scale-95 disabled:pointer-events-none disabled:opacity-50" />
    </SliderPrimitive.Root>
  );
});
BipolarSlider.displayName = "BipolarSlider";

export { BipolarSlider };
