import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import KeyRemap from "./KeyRemap.svelte";
import type { KeyAction } from "../lib/api";

afterEach(cleanup);

const key = (usage: number): KeyAction => ({ type: "key", usage });

describe("key remapping", () => {
  it("lists the keys to change in the order of the list of what they can send", () => {
    // Factory order is scrambled on purpose: Z, A, B; the actions list has A, B, Z.
    const factory = [key(0x1d), key(0x04), key(0x05)];
    const limits = { factory, actions: [key(0x04), key(0x05), key(0x1d)] } as never;
    render(KeyRemap, { props: { keys: factory, limits, editable: true, disabled: false, onchange: () => {} } });
    const select = screen.getAllByRole("combobox")[0]!;
    const labels = Array.from(select.querySelectorAll("option")).slice(1).map((o) => o.textContent);
    expect(labels).toEqual(["A", "B", "Z"]);
  });

  // Issue #218: a GMMK TKL stores a change to a media key and reads it back, but the key does not change.
  it("warns that a change to a media key may have no effect, and only for a media key", async () => {
    const factory: KeyAction[] = [key(0x04), { type: "media", usage: 0xcd }];
    const limits = { factory, actions: [key(0x04), { type: "media", usage: 0xcd }, { type: "media", usage: 0xe2 }] } as never;
    render(KeyRemap, { props: { keys: factory, limits, editable: true, disabled: false, onchange: () => {} } });
    const select = screen.getAllByRole("combobox")[0] as HTMLSelectElement;
    expect(document.querySelector(".media-note")).toBeNull();
    select.value = "0";
    await fireEvent.change(select);
    expect(document.querySelector(".media-note")).toBeNull();
    select.value = "1";
    await fireEvent.change(select);
    expect(document.querySelector(".media-note")?.textContent).toContain("does not change what the key does");
  });
});
