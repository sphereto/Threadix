import type { ComponentType } from "react";

/**
 * Settings sections added by threads: put the component in this folder and add one line here.
 * They appear after "Downloads", before "About".
 */
export const EXTRA_SECTIONS: { id: string; label: string; Component: ComponentType }[] = [];
