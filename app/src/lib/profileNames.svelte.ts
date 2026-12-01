// In-app names for mouse profiles. Kept strictly in the embedded browser's local storage so
// PeriHub never writes anything extra to a mouse's onboard memory.

const STORAGE_KEY = "perihub.profileNames";

export const MAX_PROFILE_NAME_LENGTH = 40;

type NamesByDevice = Record<string, Record<string, string>>;

function cleanName(raw: unknown): string {
  if (typeof raw !== "string") return "";
  return raw.trim().slice(0, MAX_PROFILE_NAME_LENGTH);
}

function loadNames(): NamesByDevice {
  const result: NamesByDevice = {};
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}");
    if (saved && typeof saved === "object" && !Array.isArray(saved)) {
      for (const [deviceKey, entries] of Object.entries(saved as Record<string, unknown>)) {
        if (!entries || typeof entries !== "object" || Array.isArray(entries)) continue;
        const cleaned: Record<string, string> = {};
        for (const [num, name] of Object.entries(entries as Record<string, unknown>)) {
          if (!/^[1-9]\d*$/.test(num)) continue;
          const value = cleanName(name);
          if (value) cleaned[num] = value;
        }
        if (Object.keys(cleaned).length > 0) result[deviceKey] = cleaned;
      }
    }
  } catch {
    /* storage unavailable or malformed */
  }
  return result;
}

export const profileNames = $state<{ byDevice: NamesByDevice }>({
  byDevice: loadNames(),
});

/** Device key for a Logitech mouse by USB product id (e.g. `046d:c08b`). */
export function logitechMouseKey(productId: number): string {
  return `046d:${productId.toString(16).padStart(4, "0")}`;
}

/** Custom in-app name for one profile of a mouse, or empty string if none is set. */
export function profileName(deviceKey: string, profileNumber: number): string {
  return profileNames.byDevice[deviceKey]?.[String(profileNumber)] ?? "";
}

/** Sets or clears (when blank) the in-app name for one profile of a mouse. */
export function setProfileName(deviceKey: string, profileNumber: number, raw: string): void {
  const value = cleanName(raw);
  const key = String(profileNumber);
  const next: NamesByDevice = { ...profileNames.byDevice };
  const current = { ...(next[deviceKey] ?? {}) };
  if (value) {
    current[key] = value;
    next[deviceKey] = current;
  } else {
    delete current[key];
    if (Object.keys(current).length > 0) next[deviceKey] = current;
    else delete next[deviceKey];
  }
  profileNames.byDevice = next;
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    /* storage unavailable */
  }
}

/** Reloads names from localStorage (used by tests). */
export function reloadProfileNames(): void {
  profileNames.byDevice = loadNames();
}
