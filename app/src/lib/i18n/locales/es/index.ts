import shell from "./shell";
import dialogs from "./dialogs";
import settings from "./settings";
import mouse from "./mouse";
import devices from "./devices";
import gameLighting from "./gameLighting";

export default { ...shell, ...dialogs, ...settings, ...mouse, ...devices, ...gameLighting } as Record<string, string>;
