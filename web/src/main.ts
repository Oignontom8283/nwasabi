import { createApp } from "vue";
import App from "./App.vue";
import { i18n } from "./i18n.js";
import "./style.css";
import logo from "../../assets/logo/logo-bordered.svg?url";

createApp(App).use(i18n).mount("#app");

// The site is no longer installable nor kept offline: we remove the service worker and the cache that older versions may have installed.
if ("serviceWorker" in navigator) {
  void navigator.serviceWorker.getRegistrations().then((all) => all.forEach((one) => void one.unregister())).catch(() => {});
  void caches?.keys().then((names) => names.filter((name) => name.startsWith("nwasabi-")).forEach((name) => void caches.delete(name))).catch(() => {});
}

// Tab icon: read from assets/logo, like the other images. The static page cannot name it, because its address
// changes with the mode (development or built site, where it carries a fingerprint).
document.head.append(Object.assign(document.createElement("link"), { rel: "icon", type: "image/svg+xml", href: logo }));
