/**
 * The listeners for a dialog that closes on a click beside it. A press that starts inside and ends beside it, such as
 * a selection of text, is also a click on the dialog, and must not close it.
 */
export function onBackdropClick(close: (event: Event) => void) {
  let pressed = false;

  return {
    pointerdown(event: Event): void {
      pressed = event.target === event.currentTarget;
    },
    click(event: Event): void {
      if (pressed && event.target === event.currentTarget) {
        close(event);
      }
    },
  };
}
