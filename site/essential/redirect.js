(() => {
  "use strict";

  // Old homepage section & brand anchors -> new flat-page targets (relative to EN root or IT /it/ root).
  const HOME_ANCHOR_ROUTES = Object.freeze({
    devices: "devices.html",
    "by-brand-title": "devices.html",
    features: "index.html#features",
    download: "download.html",
    get: "download.html",
    windows: "download.html#windows",
    linux: "download.html#linux",
    desktop: "download.html#linux",
    support: "support.html",
    "test-report": "contribute.html",
    limits: "devices.html",
    artery: "devices.html#brand-artery",
    asus: "devices.html#brand-asus",
    "attack-shark": "devices.html#brand-attack-shark",
    "cooler-master": "devices.html#brand-cooler-master",
    corsair: "devices.html#brand-corsair",
    evga: "devices.html#brand-evga",
    evision: "devices.html#brand-evision",
    glorious: "devices.html#brand-glorious",
    lamzu: "devices.html#brand-lamzu",
    logitech: "devices.html#brand-logitech",
    mchose: "devices.html#brand-mchose",
    pulsar: "devices.html#brand-pulsar",
    razer: "devices.html#brand-razer",
    redragon: "devices.html#brand-redragon",
    roccat: "devices.html#brand-roccat",
    sinowealth: "devices.html#brand-sinowealth",
    steelseries: "devices.html#brand-steelseries",
    wraith: "devices.html#brand-wraith",
    yjx: "devices.html#brand-yjx",
  });

  function decodeHashId() {
    const rawHash = window.location.hash || "";
    if (!rawHash || rawHash.length < 2) return "";
    try {
      return decodeURIComponent(rawHash.slice(1)).trim();
    } catch {
      return rawHash.slice(1).trim();
    }
  }

  function isHomePath(pathname) {
    const clean = (pathname || "/").replace(/\/+$/, "");
    return (
      clean === "" ||
      clean === "/index.html" ||
      clean === "/it" ||
      clean === "/it/index.html" ||
      (/\/index\.html$/.test(clean) && !/\/(devices|de|es|fr|pl|pt-br|tr|zh)\//.test(clean))
    );
  }

  function routeHomeAnchor() {
    if (!isHomePath(window.location.pathname)) return false;
    const id = decodeHashId();
    if (!id) return false;
    // If the current home page already defines this anchor, stay on page.
    if (document.getElementById(id)) return false;
    const target = HOME_ANCHOR_ROUTES[id];
    if (!target) return false;
    window.location.replace(target);
    return true;
  }

  function expandHashTarget() {
    const id = decodeHashId();
    if (!id) return false;
    const target = document.getElementById(id);
    if (!target) return false;

    let el = target;
    let openedAny = false;
    let hasDetails = false;
    while (el) {
      if (el.tagName === "DETAILS") {
        hasDetails = true;
        if (!el.open) {
          el.open = true;
          openedAny = true;
        }
      }
      el = el.parentElement;
    }

    if (openedAny && typeof target.scrollIntoView === "function") {
      requestAnimationFrame(() => {
        target.scrollIntoView({ block: "start" });
      });
    }
    return hasDetails;
  }

  function handleHashNavigation() {
    if (routeHomeAnchor()) return true;
    // Avoid duplicating work if essential.js explicitly owns ancestor <details> hash expansion.
    if (window.__perihubEssentialHandlesDetailsHash === true) return false;
    return expandHashTarget();
  }

  window.PERIHUB_HOME_ANCHOR_ROUTES = HOME_ANCHOR_ROUTES;
  window.perihubRouteHomeAnchor = routeHomeAnchor;
  window.perihubExpandHashTarget = expandHashTarget;

  if (window.__perihubRedirectJsBound) return;
  window.__perihubRedirectJsBound = true;

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", handleHashNavigation, { once: true });
  } else {
    handleHashNavigation();
  }
  window.addEventListener("hashchange", handleHashNavigation);
})();
