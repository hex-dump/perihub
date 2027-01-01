/* PeriHub Essential — lightweight interactive behaviour */
(() => {
  "use strict";

  // 1. OS-aware hero download button
  const dl = document.querySelector("[data-os-download]");
  if (dl) {
    const ua = navigator.userAgent || "";
    const plat =
      (navigator.userAgentData && navigator.userAgentData.platform) ||
      navigator.platform ||
      "";
    const isMobile =
      (navigator.userAgentData && navigator.userAgentData.mobile) ||
      /Android|iPhone|iPad|iPod|IEMobile|Opera Mini|Mobile/i.test(ua);
    const isLinux = !isMobile && (/Linux/i.test(plat) || /Linux/i.test(ua));

    if (isMobile) {
      if (dl.dataset.mobileHref) dl.setAttribute("href", dl.dataset.mobileHref);
      if (dl.dataset.mobileLabel) dl.textContent = dl.dataset.mobileLabel;
    } else if (isLinux) {
      if (dl.dataset.linuxHref) dl.setAttribute("href", dl.dataset.linuxHref);
      if (dl.dataset.linuxLabel) dl.textContent = dl.dataset.linuxLabel;
    }
  }

  // 2. App screenshot tabs (mouse + keyboard)
  const tablist = document.querySelector("[data-eh-tabs]");
  if (tablist) {
    const tabs = Array.from(tablist.querySelectorAll('[role="tab"]'));
    const webpEl = document.querySelector("[data-eh-screen-webp]");
    const imgEl = document.querySelector("[data-eh-screen-img]");
    const capEl = document.querySelector("[data-eh-screen-cap]");
    const panelEl = document.getElementById("eh-screen-panel");

    const activate = (tab, moveFocus) => {
      for (const t of tabs) {
        const on = t === tab;
        t.setAttribute("aria-selected", on ? "true" : "false");
        t.setAttribute("tabindex", on ? "0" : "-1");
      }
      if (webpEl && tab.dataset.webp) webpEl.setAttribute("srcset", tab.dataset.webp);
      if (imgEl && tab.dataset.png) imgEl.setAttribute("src", tab.dataset.png);
      if (imgEl && tab.dataset.alt) imgEl.setAttribute("alt", tab.dataset.alt);
      if (capEl && tab.dataset.caption) capEl.textContent = tab.dataset.caption;
      if (panelEl && tab.id) panelEl.setAttribute("aria-labelledby", tab.id);
      if (moveFocus) tab.focus();
    };

    tablist.addEventListener("click", (e) => {
      const btn = e.target.closest('[role="tab"]');
      if (btn && tablist.contains(btn)) activate(btn, false);
    });

    tablist.addEventListener("keydown", (e) => {
      const current = document.activeElement;
      const idx = tabs.indexOf(current);
      if (idx === -1) return;

      let next = -1;
      if (e.key === "ArrowRight") next = (idx + 1) % tabs.length;
      else if (e.key === "ArrowLeft") next = (idx - 1 + tabs.length) % tabs.length;
      else if (e.key === "Home") next = 0;
      else if (e.key === "End") next = tabs.length - 1;

      if (next !== -1) {
        e.preventDefault();
        activate(tabs[next], true);
      }
    });
  }

  // 3. Native mobile menu (<details class="eh-mobile">) enhancements
  const mobileMenu = document.querySelector(".eh-mobile");
  if (mobileMenu) {
    const summary = mobileMenu.querySelector("summary");

    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape" && mobileMenu.open) {
        mobileMenu.open = false;
        if (summary) summary.focus();
      }
    });

    document.addEventListener("click", (e) => {
      if (mobileMenu.open && !mobileMenu.contains(e.target)) {
        mobileMenu.open = false;
      }
    });

    mobileMenu.addEventListener("click", (e) => {
      if (e.target.closest("a")) {
        window.setTimeout(() => {
          mobileMenu.open = false;
        }, 0);
      }
    });

    const mq = window.matchMedia("(min-width: 861px)");
    const onResize = (ev) => {
      if (ev.matches && mobileMenu.open) mobileMenu.open = false;
    };
    if (mq.addEventListener) mq.addEventListener("change", onResize);
  }

  // 4. Preserve search params & hash when switching EN/IT on devices (desktop + mobile)
  const isDevicesPage =
    (document.body && document.body.classList.contains("eh-page-devices")) ||
    /\/devices\.html$/i.test(window.location.pathname || "");

  if (isDevicesPage) {
    const langLinks = Array.from(document.querySelectorAll(".eh-lang-link"));
    const searchInput = document.getElementById("cat-search");
    let searchEdited = false;

    for (const link of langLinks) {
      const raw = link.getAttribute("href") || "";
      link.dataset.baseHref = raw.split("#")[0].split("?")[0];
    }

    const buildSuffix = () => {
      let search = window.location.search || "";
      if (searchEdited && searchInput) {
        try {
          const params = new URLSearchParams(search);
          const q = searchInput.value.trim();
          if (q) params.set("q", q);
          else params.delete("q");
          const s = params.toString();
          search = s ? `?${s}` : "";
        } catch (_err) {
          // Keep existing search string if URLSearchParams is unavailable
        }
      }
      return `${search}${window.location.hash || ""}`;
    };

    const syncLangLinks = () => {
      const suffix = buildSuffix();
      for (const link of langLinks) {
        const base = link.dataset.baseHref;
        if (base) link.setAttribute("href", `${base}${suffix}`);
      }
    };

    if (searchInput) {
      searchInput.addEventListener("input", () => {
        searchEdited = true;
        syncLangLinks();
      });
    }

    for (const link of langLinks) {
      link.addEventListener("pointerdown", syncLangLinks);
      link.addEventListener("focus", syncLangLinks);
      link.addEventListener("click", syncLangLinks);
    }

    if (mobileMenu) {
      mobileMenu.addEventListener("toggle", () => {
        if (mobileMenu.open) syncLangLinks();
      });
    }

    window.addEventListener("hashchange", syncLangLinks);
    window.addEventListener("popstate", syncLangLinks);
    syncLangLinks();
  }
})();
