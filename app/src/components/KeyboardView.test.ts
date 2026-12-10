import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import KeyboardView from "./KeyboardView.svelte";
import { standardCaps } from "../lib/keyboardGeometry";

afterEach(cleanup);

describe("the drawn keyboard", () => {
  const caps = standardCaps("60", "iso");

  it("is one picture with a name when nothing can be picked", () => {
    render(KeyboardView, { props: { caps, legends: "it", physical: "iso", label: "Razer Huntsman Mini: 60%, Italian (ISO)" } });
    expect(screen.getByRole("img", { name: "Razer Huntsman Mini: 60%, Italian (ISO)" })).toBeTruthy();
    expect(screen.queryAllByRole("button")).toEqual([]);
  });

  it("has a button per key, one stop for Tab, and moves between keys with the arrow keys", async () => {
    const onselect = vi.fn();
    render(KeyboardView, {
      props: {
        caps, legends: "it", physical: "iso", label: "keyboard", onselect,
        led: (cap) => (cap.usage === 0x04 ? "#ff0000" : cap.usage === 0x16 ? "#000000" : null),
        describe: (cap) => (cap.usage === 0x04 ? "colour #ff0000" : ""),
        selectable: (cap) => cap.usage !== 0xf1,
      },
    });
    const keys = screen.getAllByRole("button");
    expect(keys).toHaveLength(caps.length);
    expect(keys.filter((k) => k.tabIndex === 0)).toHaveLength(1);
    const a = screen.getByRole("button", { name: "A, colour #ff0000" });
    // Italian legends: the key right of L types ò.
    expect(screen.getByRole("button", { name: "ò" })).toBeTruthy();
    a.focus();
    await fireEvent.keyDown(a, { key: "ArrowRight" });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "S" }));
    await fireEvent.keyDown(document.activeElement!, { key: "ArrowUp" });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "W" }));
    await fireEvent.click(a);
    expect(onselect).toHaveBeenCalledWith(expect.objectContaining({ usage: 0x04 }));
    // A key that cannot be picked says so and does nothing.
    const fn = screen.getByRole("button", { name: "Fn" });
    expect(fn.getAttribute("aria-disabled")).toBe("true");
    await fireEvent.click(fn);
    expect(onselect).toHaveBeenCalledTimes(1);
  });

  it("draws an LED slot only where the colour is known, dark for an LED that is off", () => {
    const { container } = render(KeyboardView, {
      props: { caps, legends: "us", physical: "iso", label: "k", led: (cap) => (cap.usage === 0x04 ? "#ff0000" : cap.usage === 0x16 ? "#000000" : null) },
    });
    expect(container.querySelectorAll(".led")).toHaveLength(2);
    expect(container.querySelectorAll(".led.off")).toHaveLength(1);
    expect(container.querySelectorAll(".cap.lit")).toHaveLength(1);
  });
});
