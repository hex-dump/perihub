(function () {
  "use strict";

  function init() {
    var root = document.querySelector(".cat-directory");
    if (!root || root.dataset.catInit === "1") return;
    root.dataset.catInit = "1";

    var searchInput = document.getElementById("cat-search");
    var brandSelect = document.getElementById("cat-brand");
    var statusSelect = document.getElementById("cat-status");
    var clearBtn = document.getElementById("cat-clear");
    var countEl = document.getElementById("cat-count");
    var listEl = document.getElementById("cat-list");
    var emptyEl = document.getElementById("cat-empty");
    var emptyResetBtn = document.getElementById("cat-empty-reset");

    if (!listEl) return;

    var items = Array.prototype.slice.call(listEl.querySelectorAll("details.cat-item"));
    var total = parseInt(root.dataset.total || String(items.length), 10) || items.length;
    var countTpl = root.dataset.countTpl || "{shown} of {total} devices";
    var countOneTpl = root.dataset.countOneTpl || "1 of {total} devices";

    var indexed = items.map(function (el) {
      return {
        el: el,
        id: el.id || "",
        brand: (el.dataset.brand || "").toLowerCase(),
        status: (el.dataset.status || "").toLowerCase(),
        haystack: (el.dataset.search || "").toLowerCase(),
      };
    });

    function tokenize(raw) {
      var trimmed = (raw || "").trim().toLowerCase();
      if (!trimmed) return [];
      return trimmed.split(/\s+/).filter(Boolean);
    }

    function matchesWholeNumericToken(haystack, tok) {
      return new RegExp("(^|[^a-z0-9])" + tok + "($|[^a-z0-9])").test(haystack);
    }

    function matchesTokens(haystack, tokens) {
      for (var i = 0; i < tokens.length; i++) {
        var tok = tokens[i];
        if (/^\d{1,2}$/.test(tok)) {
          if (matchesWholeNumericToken(haystack, tok)) continue;
          return false;
        }
        if (haystack.indexOf(tok) !== -1) continue;
        var compact = tok.replace(/[^a-z0-9]+/g, "");
        if (compact) {
          if (/^\d{1,2}$/.test(compact)) {
            if (matchesWholeNumericToken(haystack, compact)) continue;
            return false;
          }
          if (haystack.indexOf(compact) !== -1) continue;
        }
        return false;
      }
      return true;
    }

    function updateCount(shown) {
      if (!countEl) return;
      var tpl = shown === 1 ? countOneTpl : countTpl;
      countEl.textContent = tpl
        .replace("{shown}", String(shown))
        .replace("{total}", String(total));
    }

    function applyFilter() {
      var tokens = tokenize(searchInput ? searchInput.value : "");
      var brand = brandSelect ? brandSelect.value.toLowerCase() : "";
      var status = statusSelect ? statusSelect.value.toLowerCase() : "";

      var shown = 0;
      for (var i = 0; i < indexed.length; i++) {
        var item = indexed[i];
        var ok = true;
        if (brand && item.brand !== brand) ok = false;
        if (ok && status && item.status !== status) ok = false;
        if (ok && tokens.length && !matchesTokens(item.haystack, tokens)) ok = false;

        item.el.hidden = !ok;
        if (ok) shown++;
      }

      updateCount(shown);
      if (emptyEl) emptyEl.hidden = shown > 0;
      if (clearBtn) {
        var hasFilter = Boolean(tokens.length || brand || status);
        clearBtn.disabled = !hasFilter;
      }
    }

    function resetFilters(opts) {
      if (searchInput) searchInput.value = "";
      if (brandSelect) brandSelect.value = "";
      if (statusSelect) statusSelect.value = "";
      applyFilter();

      if (opts && opts.clearQuery && window.history && window.history.replaceState) {
        try {
          var url = new URL(window.location.href);
          if (url.searchParams.has("q")) {
            url.searchParams.delete("q");
            window.history.replaceState(null, "", url.pathname + url.search + url.hash);
          }
        } catch (_err) {
          // Ignore on non-standard schemes
        }
      }

      if (opts && opts.focusSearch && searchInput) {
        searchInput.focus();
      }
    }

    function hasBrandOption(slug) {
      if (!brandSelect || !slug) return false;
      for (var i = 0; i < brandSelect.options.length; i++) {
        if (brandSelect.options[i].value.toLowerCase() === slug) return true;
      }
      return false;
    }

    function openModelById(elementId) {
      var target = document.getElementById(elementId);
      if (!target || !target.classList.contains("cat-item")) return false;

      if (target.hidden) {
        resetFilters({ clearQuery: false, focusSearch: false });
      }
      target.open = true;
      if (typeof target.scrollIntoView === "function") {
        target.scrollIntoView({ behavior: "smooth", block: "nearest" });
      }
      var summary = target.querySelector("summary");
      if (summary && typeof summary.focus === "function") {
        try {
          summary.focus({ preventScroll: true });
        } catch (_err) {
          summary.focus();
        }
      }
      return true;
    }

    function applyHash() {
      var rawHash = (window.location.hash || "").replace(/^#/, "");
      if (!rawHash) return;
      var hash;
      try {
        hash = decodeURIComponent(rawHash).trim();
      } catch (_err) {
        hash = rawHash.trim();
      }
      if (!hash) return;

      if (hash.indexOf("model-") === 0) {
        openModelById(hash);
        return;
      }

      if (hash.indexOf("brand-") === 0) {
        var slug = hash.slice(6).toLowerCase();
        if (hasBrandOption(slug)) {
          if (searchInput) searchInput.value = "";
          if (statusSelect) statusSelect.value = "";
          brandSelect.value = slug;
          applyFilter();
          if (typeof root.scrollIntoView === "function") {
            root.scrollIntoView({ behavior: "smooth", block: "start" });
          }
        }
        return;
      }

      // Graceful fallback if someone links directly to #<catalog-id> or #<brand-slug>
      if (openModelById("model-" + hash)) return;
      var lower = hash.toLowerCase();
      if (hasBrandOption(lower)) {
        if (searchInput) searchInput.value = "";
        if (statusSelect) statusSelect.value = "";
        brandSelect.value = lower;
        applyFilter();
      }
    }

    function copyText(text, done) {
      if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
        navigator.clipboard.writeText(text).then(
          function () { done(true); },
          function () { done(fallbackCopy(text)); }
        );
        return;
      }
      done(fallbackCopy(text));
    }

    function fallbackCopy(text) {
      try {
        var ta = document.createElement("textarea");
        ta.value = text;
        ta.setAttribute("readonly", "");
        ta.style.position = "fixed";
        ta.style.opacity = "0";
        document.body.appendChild(ta);
        ta.select();
        var ok = document.execCommand("copy");
        document.body.removeChild(ta);
        return Boolean(ok);
      } catch (_err) {
        return false;
      }
    }

    listEl.addEventListener("click", function (ev) {
      var btn = ev.target && ev.target.closest ? ev.target.closest(".cat-share") : null;
      if (!btn) return;
      var targetId = btn.getAttribute("data-share");
      if (!targetId) return;

      var base = window.location.href.split("#")[0].split("?")[0];
      var shareUrl = base + "#" + targetId;

      if (window.history && window.history.replaceState) {
        try {
          window.history.replaceState(null, "", "#" + targetId);
        } catch (_err) {
          // Ignore
        }
      }

      var copyLabel = btn.getAttribute("data-copy-label") || "Copy link";
      var copiedLabel = btn.getAttribute("data-copied-label") || "Copied";

      copyText(shareUrl, function (ok) {
        if (!ok) return;
        btn.textContent = copiedLabel;
        btn.setAttribute("aria-label", copiedLabel);
        if (btn._catTimer) clearTimeout(btn._catTimer);
        btn._catTimer = setTimeout(function () {
          btn.textContent = copyLabel;
          btn.removeAttribute("aria-label");
        }, 1800);
      });
    });

    if (searchInput) searchInput.addEventListener("input", applyFilter);
    if (brandSelect) brandSelect.addEventListener("change", applyFilter);
    if (statusSelect) statusSelect.addEventListener("change", applyFilter);
    if (clearBtn) {
      clearBtn.addEventListener("click", function () {
        resetFilters({ clearQuery: true, focusSearch: true });
      });
    }
    if (emptyResetBtn) {
      emptyResetBtn.addEventListener("click", function () {
        resetFilters({ clearQuery: true, focusSearch: true });
      });
    }

    window.addEventListener("hashchange", applyHash);

    // Apply ?q= from homepage if present
    try {
      var params = new URLSearchParams(window.location.search);
      var initialQ = params.get("q");
      if (initialQ && searchInput) {
        searchInput.value = initialQ;
      }
    } catch (_err) {
      // Ignore if URLSearchParams unavailable
    }

    applyFilter();
    applyHash();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
