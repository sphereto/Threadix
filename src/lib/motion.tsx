import type { ReactNode } from "react";
import { LazyMotion, MotionConfig, MotionGlobalConfig, domMax } from "motion/react";

/**
 * One place for how things move. CSS uses the --dur-* / --ease-* tokens in styles/tokens.css; components that need
 * layout animation, exit animation or interruptible springs use Motion with the presets below.
 *
 * Rules: animate transform and opacity only; every animation can be interrupted by the next action;
 * OS "reduce motion" turns movement off (MotionConfig below, and the media query in styles/base.css).
 */
export const spring = { type: "spring", stiffness: 720, damping: 46, mass: 0.7 } as const;
/** things that appear: quick and decisive */
export const enter = { duration: 0.16, ease: [0.16, 1, 0.3, 1] } as const;
/** things that leave: faster than they came */
export const leave = { duration: 0.12, ease: [0.5, 0, 0.75, 0] } as const;

export function MotionRoot({ children }: { children: ReactNode }) {
  return (
    <MotionConfig reducedMotion="user" transition={spring}>
      <LazyMotion features={domMax} strict>
        {children}
      </LazyMotion>
    </MotionConfig>
  );
}

/** Switch every Threadix animation on or off at runtime (the lab uses it to compare against the original, instant behaviour). */
export function setMotionEnabled(on: boolean) {
  document.documentElement.dataset.motion = on ? "on" : "off";
  MotionGlobalConfig.skipAnimations = !on;
}
