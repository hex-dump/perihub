// "Record the official software" on the Send a report page: the steps the user goes through while
// PeriHub records what the official software sends the device (docs/captures.md).

import { t } from "./i18n/index.svelte";

/** What official software can change, as the device request form lists it; each one ticked is a step. */
export interface Capability {
  id: string;
  label: string;
  /** What to do in the official software during the step. */
  step: string;
}

export function capabilities(): Capability[] {
  return [
    { id: "dpi", label: t("settings.rec.dpi.label"), step: t("settings.rec.dpi.step") },
    { id: "polling", label: t("settings.rec.polling.label"), step: t("settings.rec.polling.step") },
    { id: "lighting", label: t("settings.rec.lighting.label"), step: t("settings.rec.lighting.step") },
    { id: "buttons", label: t("settings.rec.buttons.label"), step: t("settings.rec.buttons.step") },
    { id: "macros", label: t("settings.rec.macros.label"), step: t("settings.rec.macros.step") },
    { id: "profiles", label: t("settings.rec.profiles.label"), step: t("settings.rec.profiles.step") },
    { id: "battery", label: t("settings.rec.battery.label"), step: t("settings.rec.battery.step") },
  ];
}

/** The last step of every recording. */
export function putBackStep(): string {
  return t("settings.rec.putBack");
}

/** The longest note or step a user can write: the recording has to fit in a report. */
export const MAX_STEP = 200;

/** The steps for what was ticked, in the form's order, then one per line of "something else", then putting back. */
export function recordingSteps(picked: string[], other: string): string[] {
  const steps = capabilities().filter((c) => picked.includes(c.id)).map((c) => c.step);
  for (const line of other.split("\n")) {
    const text = line.trim().slice(0, MAX_STEP);
    if (text) steps.push(text);
  }
  return steps.length ? [...steps, putBackStep()] : [];
}

/** A step's name in the recording: its first words, and what the user noted they changed. */
export function stepName(step: string, note: string): string {
  const short = step.split(":")[0].slice(0, MAX_STEP);
  const said = note.trim().slice(0, MAX_STEP);
  return said ? `${short} (${said})` : short;
}
