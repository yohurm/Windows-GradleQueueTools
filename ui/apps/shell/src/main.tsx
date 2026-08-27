import { render } from "solid-js/web";

import { App, registerModule } from "@yohu/app";
import { descriptor as queue } from "@yohu/module-queue";
import { descriptor as slots } from "@yohu/module-slots";
import "@yohu/ui/theme.css";

registerModule(queue);
registerModule(slots);

render(() => <App />, document.getElementById("root")!);
