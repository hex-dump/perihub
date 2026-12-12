import { describe, expect, it } from "vitest";
import type { CorsairInfo } from "./api";
import { corsairTest, deviceTestFormUrl } from "./testReport";

const info: CorsairInfo = {
  product_id: 0x1b4c,
  model: "IRONCLAW RGB WIRELESS",
  kind: "mouse",
  tested: false,
  receiver: 0x1ba6,
  leds: 6,
  firmware: "5.6.7",
  mode: 1,
  polling_hz: 1000,
  dpi: 1800,
  read_errors: [],
  lighting: null,
};

describe("the device test form", () => {
  it("is the test_report form, filled in with what PeriHub read", () => {
    const fields = corsairTest(info, "0.6.1", "windows x86_64");
    const url = new URL(deviceTestFormUrl(fields, "0.6.1", "windows x86_64"));
    expect(url.origin + url.pathname).toBe("https://github.com/hex-dump/perihub/issues/new");
    expect(url.searchParams.get("template")).toBe("01_test_report.yml");
    // The short form: the title and the report, which holds the model, USB id, connection and system.
    expect([...url.searchParams.keys()]).toEqual(["template", "title", "report"]);
    const report = url.searchParams.get("report")!;
    expect(report).toContain("Firmware: 5.6.7");
    expect(report).toContain("wireless receiver 1b1c:1ba6");
    expect(report).toContain("DPI: 1800");
  });
});
