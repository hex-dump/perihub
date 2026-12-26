/** Whether the page on screen has changes that leaving it would lose: the sidebar asks first. */
export const unsaved = $state({ on: false });

/** Called by a page while it is set up. A page that closes has nothing unsaved. */
export function watchUnsaved(changed: () => boolean) {
  $effect(() => {
    unsaved.on = changed();
    return () => (unsaved.on = false);
  });
}
