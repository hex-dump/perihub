import { mount } from "svelte";
import App from "./App.svelte";
import "./styles.css";
import { initLanguage, initTheme } from "./lib/prefs.svelte";
import { watchInterfaceErrors } from "./lib/interfaceErrors";

watchInterfaceErrors();
initTheme();
void initLanguage().then(() => mount(App, { target: document.getElementById("app")! }));
