import { describe, expect, it } from "vitest";
import { isGenericDeviceName } from "./genericDeviceName";

describe("isGenericDeviceName", () => {
  it.each([
    "",
    "   ",
    "Unnamed device",
    "BY Tech USB Gaming Mouse",
    "Rongyuan 2.4G Wireless Device",
    "Compx 3-Mode Mouse",
    "Sino Wealth USB Keyboard",
    "SinoWealth 2.4G Receiver",
    "SONiX USB Keyboard",
    "ITE Device(8910)",
    "ITE Device",
    "ITE Tech. Inc. ITE Device(8595)",
    "(Standard system devices) USB OPTICAL MOUSE",
    "INSTANT USB GAMING MOUSE",
    "MosArt USB 2.4G Keyboard Mouse",
    "YICHIP 2.4G Receiver",
    "Holtek USB Gaming Keyboard",
    "Nordic 2.4G Wireless Receiver",
    "Telink 2.4G Wireless Mouse",
    "Artery USB Keyboard",
    "EVision RGB Keyboard",
    "YJX 2.4G Receiver",
    "USB-HID Keyboard",
    "Composite USB Device",
    "2.4G Wireless Receiver",
    "Gaming Mouse",
    "USB Keyboard 8910",
  ])("marks %j as generic", (name) => {
    expect(isGenericDeviceName(name)).toBe(true);
  });

  it.each([
    "Logitech G502 HERO",
    "雷蛇 毒蝰 V3",
    "罗技 305",
    "Razer Viper V3 Pro",
    "Redragon K708 Pro",
    "Corsair K70 MAX",
    "Attack Shark X11",
    "Logitech USB Optical Mouse",
    "Wireless Mouse M325",
    "RealTek MCHOSE A7 V2 Ultra+",
    "Keychron Q1 Pro",
    "8BitDo Retro Keyboard",
  ])("keeps %j as a specific model name", (name) => {
    expect(isGenericDeviceName(name)).toBe(false);
  });
});
