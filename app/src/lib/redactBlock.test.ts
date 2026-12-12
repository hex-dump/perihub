import { describe, expect, it } from "vitest";
import { redactBlockSoftware } from "./reportWizard";
import { machineReport, machineReportBlock, splitMachineReport } from "./machineReport";

const device = { usb: "2516:0011", receiver: null, slot: null, kind: "keyboard" as const, brand: "Other", name: "Quickfire", connection: "usb" as const };
const app = { version: "0.12.0", build: null, system: "linux x86_64" };

describe("redactBlockSoftware", () => {
  it("hides a user name the tester typed in the program's name, and keeps the rest of the block", () => {
    const block = machineReportBlock(machineReport("request", device, app, {}, {}, { software: "C:\\Users\\mario\\CMTool.exe" }));
    const r = redactBlockSoftware(block, ["mario"]);
    expect(r.block).not.toContain("mario");
    expect(r.hidden.length).toBeGreaterThan(0);
    const json = JSON.parse(r.block.split("\n")[1]);
    expect(json.usb).toBe("2516:0011");
    expect(json.name).toBe("Quickfire");
    expect(splitMachineReport("text\n" + r.block).block).toBe(r.block);
  });

  it("leaves a block without a program as it is", () => {
    const block = machineReportBlock(machineReport("request", device, app, {}, {}));
    expect(redactBlockSoftware(block, ["mario"])).toEqual({ block, hidden: [] });
  });
});
