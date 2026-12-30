// @vitest-environment happy-dom
import { expect, it, vi } from 'vitest';
import { createApp, h, nextTick, ref } from 'vue';
import ChartDataDialog from './ChartDataDialog.vue';
import ReportDialog from './ReportDialog.vue';

it('cannot be closed in any way while it is locked', async () => {
  const locked = ref(true);
  const close = vi.fn();
  const app = createApp(() => h(ReportDialog, { title: 'Token', locked: locked.value, onClose: close }));
  app.mount(document.body);
  const dialog = document.querySelector('dialog')!;
  const button = dialog.querySelector<HTMLButtonElement>('[aria-label="Close"]')!;
  const escape = () => dialog.dispatchEvent(new Event('cancel', { cancelable: true }));

  expect(button.disabled).toBe(true);
  expect(escape()).toBe(false);
  dialog.click();
  expect(dialog.open).toBe(true);
  // What a browser does at the second Escape in a row.
  dialog.close();
  await nextTick();
  expect([dialog.open, close.mock.calls.length]).toEqual([true, 0]);

  locked.value = false;
  await nextTick();
  expect(escape()).toBe(true);
  button.click();
  await vi.waitFor(() => expect(close).toHaveBeenCalledOnce());
  app.unmount();
});

it.each([
  ['a form', ReportDialog, { title: 'Add' }],
  ['a table', ChartDataDialog, { title: 'Data', fileName: 'data', headers: [], rows: [] }],
])('closes %s on a click beside it, not at the end of a drag from inside', async (_, component, props) => {
  const close = vi.fn();
  const app = createApp(component, { ...props, onClose: close });
  app.mount(document.body);
  const dialog = document.querySelector('dialog')!;
  const press = (from: Element) => {
    from.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    // Where the button is let go, the browser sends the click.
    dialog.click();
  };

  press(dialog.querySelector('h2')!);
  await nextTick();
  expect([dialog.open, close.mock.calls.length]).toEqual([true, 0]);

  press(dialog);
  await vi.waitFor(() => expect(close).toHaveBeenCalledOnce());
  app.unmount();
});
