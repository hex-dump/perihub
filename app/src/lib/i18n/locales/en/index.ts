// The English messages, one file per area. Keys are "area.name"; plural variants end in .one / .other.
import shell from "./shell";
import dialogs from "./dialogs";
import settings from "./settings";
import mouse from "./mouse";
import devices from "./devices";
import gameLighting from "./gameLighting";

export default { ...shell, ...dialogs, ...settings, ...mouse, ...devices, ...gameLighting } as const;
