import { cleanup, fireEvent, render, screen, within } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";

import SupportedDevices from "./SupportedDevices.svelte";
import { brands as generated, byLevel, type DeviceBrand } from "../lib/devices";

const brands: DeviceBrand[] = [
  {
    brand: "Acme",
    models: [
      { name: "Alpha", kind: "mouse", level: "supported" },
      { name: "Beta", kind: "mouse", level: "experimental" },
      { name: "Gamma", kind: "keyboard", level: "experimental" },
    ],
  },
  { brand: "Zed", models: [{ name: "Zee", kind: "mouse", level: "read_only" }] },
];

afterEach(cleanup);

describe("SupportedDevices", () => {
  it("shows each brand with how many models are at each level", () => {
    render(SupportedDevices, { brands });
    expect(screen.getByText(/4 models from 2 brands/)).toBeTruthy();
    const acme = screen.getByText("Acme").closest("details")!;
    expect(within(acme).getByText("1 supported")).toBeTruthy();
    expect(within(acme).getByText("2 experimental")).toBeTruthy();
    expect(within(acme).queryByText(/read-only/)).toBeNull();
    const zed = screen.getByText("Zed").closest("details")!;
    expect(within(zed).getByText("1 read-only")).toBeTruthy();
  });

  it("opens a brand to its models, split by type and then by level", async () => {
    render(SupportedDevices, { brands });
    const acme = screen.getByText("Acme").closest("details")!;
    expect(acme.open).toBe(false);
    await fireEvent.click(within(acme).getByText("Acme"));
    expect(acme.open).toBe(true);
    const types = within(acme).getAllByRole("heading", { level: 4 });
    expect(types.map((h) => h.textContent!.replace(/\s+/g, " ").trim())).toEqual(["Mice 2", "Keyboards 1"]);
    const mice = types[0].closest(".type") as HTMLElement;
    expect(within(mice).getByText("tested on real hardware")).toBeTruthy();
    expect(within(mice).getAllByRole("list").map((l) => within(l).getAllByRole("listitem").map((i) => i.textContent))).toEqual([["Alpha"], ["Beta"]]);
    const keyboards = types[1].closest(".type") as HTMLElement;
    expect(within(keyboards).getAllByRole("listitem").map((i) => i.textContent)).toEqual(["Gamma"]);
  });

  it("filters by level, with the count of each level on its button", async () => {
    render(SupportedDevices, { brands });
    const levels = screen.getByRole("group", { name: "Support level" });
    expect(within(levels).getByRole("button", { name: /All\s*4/ })).toBeTruthy();
    await fireEvent.click(within(levels).getByRole("button", { name: /Supported\s*1/ }));
    expect(screen.getByRole("status").textContent).toContain("Models found: 1");
    expect(screen.queryByText("Zed")).toBeNull();
    const acme = screen.getByText("Acme").closest("details")!;
    expect(acme.open).toBe(true);
    expect(within(acme).getByText("Alpha")).toBeTruthy();
    expect(within(acme).queryByText("Beta")).toBeNull();
    expect(screen.getByText("Supported: tested on real hardware.")).toBeTruthy();
  });

  it("finds a model by name, whatever the spaces and case, and by brand and name", async () => {
    render(SupportedDevices, { brands });
    const search = screen.getByRole("searchbox", { name: "Find a device" });
    await fireEvent.input(search, { target: { value: "GAM ma" } });
    expect(screen.getByText("Gamma")).toBeTruthy();
    expect(screen.queryByText("Alpha")).toBeNull();
    expect(screen.queryByText("Zed")).toBeNull();
    expect(within(screen.getByRole("group", { name: "Support level" })).getByRole("button", { name: /Experimental\s*1/ })).toBeTruthy();
    await fireEvent.input(search, { target: { value: "zed zee" } });
    expect(screen.getByText("Zee")).toBeTruthy();
  });

  it("filters by device type", async () => {
    render(SupportedDevices, { brands });
    await fireEvent.change(screen.getByRole("combobox", { name: "Device type" }), { target: { value: "keyboard" } });
    expect(screen.getByText("Gamma")).toBeTruthy();
    expect(screen.queryByText("Beta")).toBeNull();
  });

  it("offers the matches the filters hide", async () => {
    render(SupportedDevices, { brands });
    await fireEvent.click(within(screen.getByRole("group", { name: "Support level" })).getByRole("button", { name: /Read-only/ }));
    await fireEvent.input(screen.getByRole("searchbox"), { target: { value: "beta" } });
    expect(screen.getByText("No model matches.")).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Show the matches in every level and type (1)" }));
    expect(screen.getByText("Beta")).toBeTruthy();
  });

  it("uses the exact revision and finds standalone receivers", async () => {
    render(SupportedDevices);
    const search = screen.getByRole("searchbox");
    for (const [id, level] of [["1532:00C2", "experimental"], ["1532:00b6", "supported"]]) {
      await fireEvent.input(search, { target: { value: id } });
      const row = screen.getByText("DeathAdder V3 Pro (Wired)").closest("details")!;
      expect(within(row).getByText("1 " + level)).toBeTruthy();
    }
    await fireEvent.input(search, { target: { value: "Logitech LIGHTSPEED receiver" } });
    expect(screen.getByText("LIGHTSPEED receiver")).toBeTruthy();
  });

  it("lists the generated brands by default", () => {
    render(SupportedDevices);
    expect(generated.length).toBeGreaterThan(5);
    for (const b of generated) expect(screen.getByText(b.brand)).toBeTruthy();
  });
});

describe("generated devices", () => {
  it("has every model once, under a known level", () => {
    for (const b of generated) {
      const names = b.models.map((m) => m.name);
      expect(new Set(names).size).toBe(names.length);
      expect(byLevel(b.models).reduce((n, l) => n + l.models.length, 0)).toBe(b.models.length);
    }
  });

  it("includes the tested devices", () => {
    const find = (brand: string, name: string) => generated.find((b) => b.brand === brand)?.models.find((m) => m.name === name);
    expect(find("SteelSeries", "Apex 3 TKL")?.level).toBe("supported");
    expect(find("Logitech", "G502 HERO")?.level).toBe("supported");
  });
});
