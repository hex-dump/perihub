// The English messages, one file per area. Keys are "area.name"; plural variants end in .one / .other.
import shell from "./shell";
import dialogs from "./dialogs";
import settings from "./settings";
import mouse from "./mouse";
import devices from "./devices";

export default { ...shell, ...dialogs, ...settings, ...mouse, ...devices } as const;
