import { describe, expect, it, vi } from "vitest";
import { dialogCancel } from "./dismiss";

describe("dialogCancel", () => {
  const cancel = (target: EventTarget, currentTarget: EventTarget) => ({ target, currentTarget, preventDefault: vi.fn() });

  it("closes the dialog that was cancelled, through its owner", () => {
    const [dialog, dismiss] = [new EventTarget(), vi.fn()];
    const event = cancel(dialog, dialog);
    dialogCancel(dismiss)(event);
    expect(dismiss).toHaveBeenCalledOnce();
    expect(event.preventDefault).toHaveBeenCalledOnce();
  });

  it("leaves the dialog under a nested one open", () => {
    const dismiss = vi.fn();
    dialogCancel(dismiss)(cancel(new EventTarget(), new EventTarget()));
    expect(dismiss).not.toHaveBeenCalled();
  });
});
