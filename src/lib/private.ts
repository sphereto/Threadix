/** Private tab ids start with "p" (see the workspace store): nothing about them is saved. */
export const isPrivate = (tabId: string) => tabId.startsWith("p");
