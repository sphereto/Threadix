/** Takes a part of the page out of reach of the mouse and the keyboard. React 18 only passes `inert` on as text. */
export const inert = (on: boolean) => (on ? ({ inert: "" } as object) : {});
