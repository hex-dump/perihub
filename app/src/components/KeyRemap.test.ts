import { cleanup, render, screen } from "@testing-library/svelte";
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
});
