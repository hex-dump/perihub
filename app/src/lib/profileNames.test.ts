import { beforeEach, describe, expect, it } from "vitest";
import {
  logitechMouseKey,
  MAX_PROFILE_NAME_LENGTH,
  profileName,
  reloadProfileNames,
  setProfileName,
} from "./profileNames.svelte";

beforeEach(() => {
  localStorage.clear();
  reloadProfileNames();
});

describe("profileNames", () => {
  it("formats Logitech mouse keys in lowercase hex", () => {
    expect(logitechMouseKey(0xc08b)).toBe("046d:c08b");
    expect(logitechMouseKey(0x0067)).toBe("046d:0067");
  });

  it("saves, trims, and clears names per device and profile", () => {
    const key = "046d:c08b";
    expect(profileName(key, 1)).toBe("");

    setProfileName(key, 1, "  FPS  ");
    expect(profileName(key, 1)).toBe("FPS");
    expect(profileName(key, 2)).toBe("");
    expect(JSON.parse(localStorage.getItem("perihub.profileNames")!)).toEqual({
      "046d:c08b": { "1": "FPS" },
    });

    setProfileName(key, 2, "Desktop");
    expect(profileName(key, 2)).toBe("Desktop");

    // Clearing a name removes its entry; clearing the last name removes the device entry.
    setProfileName(key, 1, "   ");
    expect(profileName(key, 1)).toBe("");
    expect(JSON.parse(localStorage.getItem("perihub.profileNames")!)).toEqual({
      "046d:c08b": { "2": "Desktop" },
    });

    setProfileName(key, 2, "");
    expect(JSON.parse(localStorage.getItem("perihub.profileNames")!)).toEqual({});
  });

  it("truncates overly long names to MAX_PROFILE_NAME_LENGTH", () => {
    const long = "a".repeat(MAX_PROFILE_NAME_LENGTH + 15);
    setProfileName("046d:c08b", 1, long);
    expect(profileName("046d:c08b", 1)).toHaveLength(MAX_PROFILE_NAME_LENGTH);
  });

  it("ignores malformed or invalid data in localStorage", () => {
    localStorage.setItem("perihub.profileNames", "{not valid json");
    reloadProfileNames();
    expect(profileName("046d:c08b", 1)).toBe("");

    localStorage.setItem(
      "perihub.profileNames",
      JSON.stringify({
        "046d:c08b": { "0": "Zero", "-1": "Neg", "1": "  Work ", "2": 123, foo: "bar" },
        bad: "nope",
      }),
    );
    reloadProfileNames();
    expect(profileName("046d:c08b", 1)).toBe("Work");
    expect(profileName("046d:c08b", 0)).toBe("");
    expect(profileName("046d:c08b", 2)).toBe("");
  });
});
