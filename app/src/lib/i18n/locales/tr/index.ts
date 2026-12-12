import shell from "./shell";
import dialogs from "./dialogs";
import settings from "./settings";
import mouse from "./mouse";
import devices from "./devices";
import gameLighting from "./gameLighting";
import ledMap from "./ledMap";

export default { ...shell, ...dialogs, ...settings, ...mouse, ...devices, ...gameLighting, ...ledMap } as Record<string, string>;
