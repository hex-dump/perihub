// Short explanations of the words a newcomer may not know, shown on hover by Term.svelte. Getters, so that
// they follow the language of the interface.
import { t } from "./i18n/index.svelte";

export const GLOSSARY = {
  get dpi() {
    return t("shell.glossary.dpi");
  },
  get polling() {
    return t("shell.glossary.polling");
  },
  get sniper() {
    return t("shell.glossary.sniper");
  },
  get gshift() {
    return t("shell.glossary.gshift");
  },
  get onboard() {
    return t("shell.glossary.onboard");
  },
};

export type GlossaryTerm = keyof typeof GLOSSARY;
