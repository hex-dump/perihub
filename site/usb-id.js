// Shared USB/Bluetooth/LIGHTSPEED hardware ID parser and catalog matcher for PeriHub's website.
// Zero dependencies, no storage, no network calls. Dual export: globalThis.PeriHubUsbId + CommonJS.
(function (root, factory) {
  const api = factory();
  root.PeriHubUsbId = api;
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  const LEVEL_META = {
    supported: { label: "Supported", led: "ok" },
    by_memory_format: { label: "Depends on the memory format", led: "dep" },
    experimental: { label: "Experimental", led: "test" },
    read_only: { label: "Read-only", led: "ro" },
    recognized: { label: "Recognized", led: "ro" },
  };

  const HEX_RE = /^[0-9a-f]+$/i;
  const HEX4_RE = /^[0-9a-f]{4}$/i;
  const HEX8_RE = /^[0-9a-f]{8}$/i;
  const HWID_HINT_RE = /\b(?:VID_|PID_)|^(?:USB|HID|BTHENUM|BTHLE|PCI|ACPI)\\/i;
  const BUS_PREFIX_RE = /(?:^|[\s,;])([A-Za-z][A-Za-z0-9]*)\\/g;

  function normText(text) {
    return String(text ?? "")
      .toLowerCase()
      .replace(/[^\p{L}\p{N}]+/gu, "");
  }

  function isSafeRelativePage(page) {
    if (typeof page !== "string" || !page) return false;
    if (/^[a-z][a-z0-9+.-]*:/i.test(page) || page.startsWith("//") || page.includes("..")) {
      return false;
    }
    return true;
  }

  function parseWinSegment(segment, hasBusPrefix) {
    // Strip any instance ID tail after a backslash; never return it.
    const clean = segment.split("\\")[0];
    const parts = clean.split("&").map((p) => p.trim()).filter(Boolean);
    let vid = null;
    let pid = null;
    let mi = null;
    let rev = null;
    let sawVid = false;
    let sawPid = false;

    for (const part of parts) {
      if (/^VID_/i.test(part)) {
        sawVid = true;
        const val = part.slice(4);
        if (!val || (HEX_RE.test(val) && val.length < 4)) {
          return { kind: "incomplete", reason: "VID must have 4 hex characters (for example VID_046D)." };
        }
        if (!HEX4_RE.test(val)) {
          return { kind: "malformed", reason: "VID contains invalid hex characters or is longer than 4 characters." };
        }
        vid = val.toLowerCase();
      } else if (/^PID_/i.test(part)) {
        sawPid = true;
        const val = part.slice(4);
        if (!val || (HEX_RE.test(val) && val.length < 4)) {
          return { kind: "incomplete", reason: "PID must have 4 hex characters (for example PID_C08B)." };
        }
        if (!HEX4_RE.test(val)) {
          return { kind: "malformed", reason: "PID contains invalid hex characters or is longer than 4 characters." };
        }
        pid = val.toLowerCase();
      } else if (/^MI_([0-9a-f]{2})$/i.test(part)) {
        mi = part.slice(3).toLowerCase();
      } else if (/^REV_([0-9a-f]{4})$/i.test(part)) {
        rev = part.slice(4).toLowerCase();
      }
      // COLxx and other trailing qualifiers are intentionally ignored.
    }

    if (!sawVid && !sawPid) {
      return {
        kind: "incomplete",
        reason: "Hardware ID is missing VID and PID (expected VID_xxxx&PID_yyyy).",
      };
    }
    if (sawVid && !sawPid) {
      return {
        kind: "incomplete",
        reason: "Missing PID. Include both VID and PID (for example 046d:c08b or VID_046D&PID_C08B).",
      };
    }
    if (!sawVid && sawPid) {
      return {
        kind: "incomplete",
        reason: "Missing VID. Include both VID and PID (for example 046d:c08b or VID_046D&PID_C08B).",
      };
    }

    const result = {
      kind: "pair",
      vid,
      pid,
      key: `${vid}:${pid}`,
      sourceFormat: hasBusPrefix ? "windows_hwid" : "vid_pid",
    };
    if (mi) result.mi = mi;
    if (rev) result.rev = rev;
    return result;
  }

  function parseWindowsLike(raw) {
    // Strip any unsupported bus prefix first; only USB\ and HID\ are accepted as bus prefixes.
    let prefixMatch;
    BUS_PREFIX_RE.lastIndex = 0;
    while ((prefixMatch = BUS_PREFIX_RE.exec(raw)) !== null) {
      const bus = prefixMatch[1].toUpperCase();
      if (bus !== "USB" && bus !== "HID") {
        return {
          kind: "malformed",
          reason: "Unsupported hardware ID prefix. Enter a USB\\ or HID\\ ID, or a VID:PID pair.",
        };
      }
    }

    // Normalize optional whitespace around '&' for bare "VID_046D & PID_C08B" input.
    // Strip instance IDs after a bus-prefixed segment before splitting on whitespace.
    let scrubbed = raw.replace(/\b(USB|HID)\\([^\\\s,;]+)\\[^\s,;]*/gi, "$1\\$2");
    scrubbed = scrubbed.replace(/\b((?:VID|PID)_[^\\\s,;]+)\\[^\s,;]*/gi, "$1");
    scrubbed = scrubbed.replace(/\s*&\s*/g, "&");

    const tokens = scrubbed.split(/[\s,;]+/).filter(Boolean);
    const pairs = [];
    const pairSet = new Set();
    let firstValid = null;
    let firstError = null;

    for (const token of tokens) {
      const busMatch = /^(USB|HID)\\(.*)$/i.exec(token);
      if (busMatch) {
        const parsed = parseWinSegment(busMatch[2], true);
        if (parsed.kind === "pair") {
          if (!pairSet.has(parsed.key)) {
            pairSet.add(parsed.key);
            pairs.push(parsed.key);
          }
          if (!firstValid) firstValid = parsed;
        } else if (!firstError) {
          firstError = parsed;
        }
      } else if (/(?:VID_|PID_)/i.test(token)) {
        const parsed = parseWinSegment(token, false);
        if (parsed.kind === "pair") {
          if (!pairSet.has(parsed.key)) {
            pairSet.add(parsed.key);
            pairs.push(parsed.key);
          }
          if (!firstValid) firstValid = parsed;
        } else if (!firstError) {
          firstError = parsed;
        }
      }
    }

    if (pairs.length > 1) {
      return { kind: "conflicting", pairs };
    }
    if (firstError) {
      return firstError;
    }
    if (firstValid) {
      return firstValid;
    }
    return {
      kind: "incomplete",
      reason: "Hardware ID is incomplete. Enter a full VID:PID pair (for example 046d:c08b).",
    };
  }

  function parseColonLike(raw) {
    // Strip any trailing instance segment starting with backslash so it is never inspected or leaked.
    const safe = raw.replace(/\\[^\r\n]*/g, "");

    // Collect valid exact 4:4 hex pairs first (supports optional 0x prefix and spaces around ':').
    const validPairs = [];
    const pairSet = new Set();
    const pairRe = /(?:^|[\s,;])(?:0x)?([0-9a-f]{4})\s*:\s*(?:0x)?([0-9a-f]{4})(?=$|[\s,;])/gi;
    let m;
    while ((m = pairRe.exec(safe)) !== null) {
      const key = `${m[1].toLowerCase()}:${m[2].toLowerCase()}`;
      if (!pairSet.has(key)) {
        pairSet.add(key);
        validPairs.push({ vid: m[1].toLowerCase(), pid: m[2].toLowerCase(), key });
      }
    }

    // Check for malformed or incomplete colon tokens (ignoring lsusb-style "004: ID").
    const colonTokenRe = /(?:^|[\s,;])([^\s,;]*:[^\s,;]*)(?=$|[\s,;])/g;
    let sawMalformed = null;
    let sawIncomplete = null;
    while ((m = colonTokenRe.exec(safe)) !== null) {
      const tok = m[1];
      if (!tok.includes(":")) continue;
      // Ignore single-word spacing handled separately below.
      if (tok === ":") continue;
      // Skip "004:" when immediately followed by whitespace and a valid pair (e.g. lsusb line).
      if (/^[0-9]+:$/.test(tok) && validPairs.length > 0) continue;

      const pieces = tok.split(":");
      if (pieces.length !== 2) {
        sawMalformed = {
          kind: "malformed",
          reason: "Expected a single VID:PID pair separated by one colon (for example 046d:c08b).",
        };
        continue;
      }
      const left = pieces[0].replace(/^0x/i, "");
      const right = pieces[1].replace(/^0x/i, "");

      if (left.length === 0 && right.length === 0) {
        sawIncomplete = {
          kind: "incomplete",
          reason: "Enter both a 4-character VID and a 4-character PID (for example 046d:c08b).",
        };
      } else if (
        (left.length === 0 && HEX_RE.test(right) && right.length <= 4) ||
        (right.length === 0 && HEX_RE.test(left) && left.length <= 4)
      ) {
        sawIncomplete = {
          kind: "incomplete",
          reason: "Enter both VID and PID (for example 046d:c08b).",
        };
      } else if (
        HEX_RE.test(left) &&
        HEX_RE.test(right) &&
        left.length <= 4 &&
        right.length <= 4
      ) {
        if (left.length < 4 || right.length < 4) {
          sawIncomplete = {
            kind: "incomplete",
            reason: "Both VID and PID must have exactly 4 hex characters (for example 046d:c08b).",
          };
        }
      } else if (
        (left && HEX_RE.test(left)) ||
        (right && HEX_RE.test(right)) ||
        /^[0-9a-z]+$/i.test(left) && /^[0-9a-z]+$/i.test(right) && left.length <= 6 && right.length <= 6
      ) {
        // Guard against ordinary words like "model:foo" while catching hex typos like "046d:c08z" or "046d:c08b1".
        const looksHexish =
          /^[0-9a-f]+$/i.test(left) ||
          /^[0-9a-f]+$/i.test(right) ||
          ((left.length === 4 || left.length === 5) && (right.length === 4 || right.length === 5) && /[0-9]/.test(left + right));
        if (looksHexish) {
          sawMalformed = {
            kind: "malformed",
            reason: "VID and PID must each be exactly 4 hexadecimal characters (0-9, a-f).",
          };
        }
      }
    }

    // Handle bare trailing/leading colon with spaces like "046d :" or ": c08b".
    if (!validPairs.length && !sawMalformed && !sawIncomplete) {
      const spacedPair = /^(?:0x)?([0-9a-z]+)\s*:\s*(?:0x)?([0-9a-z]+)$/i.exec(safe.trim());
      if (spacedPair) {
        const left = spacedPair[1];
        const right = spacedPair[2];
        if (HEX4_RE.test(left) && HEX4_RE.test(right)) {
          return {
            kind: "pair",
            vid: left.toLowerCase(),
            pid: right.toLowerCase(),
            key: `${left.toLowerCase()}:${right.toLowerCase()}`,
            sourceFormat: "colon",
          };
        }
        if (HEX_RE.test(left) && HEX_RE.test(right) && left.length <= 4 && right.length <= 4) {
          return {
            kind: "incomplete",
            reason: "Both VID and PID must have exactly 4 hex characters (for example 046d:c08b).",
          };
        }
        if (/[0-9]/.test(left + right)) {
          return {
            kind: "malformed",
            reason: "VID and PID must each be exactly 4 hexadecimal characters (0-9, a-f).",
          };
        }
      }
      if (/^(?:0x)?[0-9a-f]{1,4}\s*:\s*$/i.test(safe.trim()) || /^\s*:\s*(?:0x)?[0-9a-f]{1,4}$/i.test(safe.trim())) {
        return {
          kind: "incomplete",
          reason: "Enter both VID and PID (for example 046d:c08b).",
        };
      }
    }

    if (validPairs.length > 1) {
      return { kind: "conflicting", pairs: validPairs.map((p) => p.key) };
    }
    if (sawMalformed) return sawMalformed;
    if (validPairs.length === 1) {
      return {
        kind: "pair",
        vid: validPairs[0].vid,
        pid: validPairs[0].pid,
        key: validPairs[0].key,
        sourceFormat: "colon",
      };
    }
    if (sawIncomplete) return sawIncomplete;
    return null;
  }

  function parseQuery(rawInput) {
    const raw = String(rawInput ?? "").trim();
    if (!raw) return { kind: "empty" };

    // 1. Windows hardware ID / VID_... & PID_... formats.
    if (HWID_HINT_RE.test(raw) || /(?:VID_|PID_)/i.test(raw)) {
      return parseWindowsLike(raw);
    }

    // 2. Colon-separated VID:PID (including lsusb lines, conflicting pairs, partial/malformed IDs).
    if (raw.includes(":")) {
      const colonParsed = parseColonLike(raw);
      if (colonParsed) return colonParsed;
    }

    // 3. Exact compact 8-hex pair ("046DC08B", "046d c08b", "046d-c08b").
    const compactMatch = /^([0-9a-f]{4})[\s-]+([0-9a-f]{4})$/i.exec(raw);
    if (compactMatch) {
      const vid = compactMatch[1].toLowerCase();
      const pid = compactMatch[2].toLowerCase();
      return {
        kind: "pair",
        vid,
        pid,
        key: `${vid}:${pid}`,
        sourceFormat: "compact8",
      };
    }
    if (HEX8_RE.test(raw)) {
      const vid = raw.slice(0, 4).toLowerCase();
      const pid = raw.slice(4, 8).toLowerCase();
      return {
        kind: "pair",
        vid,
        pid,
        key: `${vid}:${pid}`,
        sourceFormat: "compact8",
      };
    }

    // 4. Exact 4-hex product/vendor ID (optionally prefixed with 0x).
    const hex4Stripped = raw.replace(/^0x/i, "");
    if (HEX4_RE.test(hex4Stripped)) {
      return {
        kind: "hex4",
        value: hex4Stripped.toLowerCase(),
      };
    }

    // 5. Fallback: safe normalized text query (never returns raw HTML/script).
    return {
      kind: "text",
      normalized: normText(raw),
    };
  }

  function normalizeLinux(lx) {
    if (!lx || typeof lx !== "object") return null;
    const kind = typeof lx.kind === "string" ? lx.kind : null;
    if (!kind) return null;
    const out = {
      kind,
      openByDefault: Boolean(lx.open_by_default ?? lx.openByDefault),
    };
    if (typeof lx.interface === "number" && Number.isInteger(lx.interface)) {
      out.interface = lx.interface;
    }
    return out;
  }

  function normalizeConfirmedBy(cb) {
    if (!cb || typeof cb !== "object") return null;
    const out = {};
    if (cb.maintainer) out.maintainer = true;
    if (typeof cb.login === "string" && cb.login) out.login = cb.login;
    if (typeof cb.issue === "number" && Number.isInteger(cb.issue) && cb.issue > 0) {
      out.issue = cb.issue;
    }
    const ids = cb.confirmed_ids || cb.confirmedIds;
    if (Array.isArray(ids) && ids.length) {
      out.confirmedIds = ids.map((id) => String(id).toLowerCase());
    }
    return Object.keys(out).length ? out : null;
  }

  function normalizeVariant(v, fallbackLevel) {
    const usbIds = Array.isArray(v.usb_ids)
      ? v.usb_ids
      : Array.isArray(v.u)
        ? v.u
        : [];
    const wirelessId = typeof v.wireless_id === "string"
      ? v.wireless_id
      : typeof v.w === "string"
        ? v.w
        : null;
    const bluetoothId = typeof v.bluetooth_id === "string"
      ? v.bluetooth_id
      : typeof v.bt === "string"
        ? v.bt
        : null;
    const transports = Array.isArray(v.transports)
      ? v.transports
      : Array.isArray(v.t)
        ? v.t
        : [];
    const level = typeof v.level === "string"
      ? v.level
      : typeof v.l === "string"
        ? v.l
        : fallbackLevel;
    const note = typeof v.note === "string"
      ? v.note
      : typeof v.nt === "string"
        ? v.nt
        : null;
    return {
      usbIds: usbIds.map((id) => String(id).toLowerCase()),
      wirelessId: wirelessId ? wirelessId.toLowerCase() : null,
      bluetoothId: bluetoothId ? bluetoothId.toLowerCase() : null,
      transports: transports.map((t) => String(t)),
      level: level || "recognized",
      linux: normalizeLinux(v.linux || v.lx),
      confirmedBy: normalizeConfirmedBy(v.confirmed_by || v.c),
      note: note || null,
    };
  }

  function normalizeModel(raw) {
    const brand = String(raw.brand ?? raw.b ?? "");
    const name = String(raw.name ?? raw.n ?? "");
    const fullName = String(raw.full_name ?? raw.f ?? (brand ? `${brand} ${name}` : name));
    const kind = String(raw.kind ?? raw.k ?? "");
    const page = String(raw.page ?? raw.p ?? "");
    const level = String(raw.level ?? raw.l ?? "recognized");
    const aliasesRaw = Array.isArray(raw.aliases)
      ? raw.aliases
      : Array.isArray(raw.a)
        ? raw.a
        : [];
    const variantsRaw = Array.isArray(raw.variants)
      ? raw.variants
      : Array.isArray(raw.v)
        ? raw.v
        : [];
    return {
      id: typeof raw.id === "string" ? raw.id : normText(fullName),
      brand,
      name,
      fullName,
      kind,
      page: isSafeRelativePage(page) ? page : "",
      level,
      aliases: aliasesRaw.map((a) => String(a)),
      normName: normText(name),
      normFull: normText(fullName),
      normBrandName: normText(brand + name),
      normAliases: aliasesRaw.map(normText).filter(Boolean),
      variants: variantsRaw.map((v) => normalizeVariant(v, level)),
    };
  }

  function resolveLevelLabel(level, levelLabels) {
    if (levelLabels && typeof levelLabels[level] === "string") {
      return levelLabels[level];
    }
    return LEVEL_META[level]?.label || level;
  }

  function resolveLed(level) {
    return LEVEL_META[level]?.led || "ro";
  }

  function matchVariantByPair(model, variant, key, vid, pid) {
    if (variant.usbIds.includes(key)) {
      return { matchedId: key, matchType: "usb" };
    }
    if (variant.bluetoothId && variant.bluetoothId === key) {
      return { matchedId: key, matchType: "bluetooth" };
    }
    if (
      variant.wirelessId &&
      vid === "046d" &&
      model.brand === "Logitech" &&
      variant.wirelessId === pid
    ) {
      return { matchedId: `046d:${variant.wirelessId}`, matchType: "lightspeed_wireless" };
    }
    return null;
  }

  function matchVariantByHex4(model, variant, hex4) {
    for (const id of variant.usbIds) {
      if (id === hex4 || id.endsWith(`:${hex4}`)) {
        return { matchedId: id, matchType: "usb" };
      }
    }
    if (
      variant.bluetoothId &&
      (variant.bluetoothId === hex4 || variant.bluetoothId.endsWith(`:${hex4}`))
    ) {
      return { matchedId: variant.bluetoothId, matchType: "bluetooth" };
    }
    if (variant.wirelessId && variant.wirelessId === hex4) {
      const displayId = model.brand === "Logitech" ? `046d:${variant.wirelessId}` : variant.wirelessId;
      return { matchedId: displayId, matchType: "lightspeed_wireless" };
    }
    return null;
  }

  function matchCatalog(models, parsedInput, levelLabels) {
    const parsed = typeof parsedInput === "string" ? parseQuery(parsedInput) : parsedInput;
    if (!parsed || parsed.kind === "empty" || parsed.kind === "incomplete" || parsed.kind === "malformed" || parsed.kind === "conflicting") {
      return {
        query: parsed || { kind: "empty" },
        matches: [],
        isSharedId: false,
        isCollision: false,
        hasReceiver: false,
        sharedReason: null,
      };
    }

    const list = Array.isArray(models) ? models.map(normalizeModel) : [];
    const matches = [];

    if (parsed.kind === "pair" || parsed.kind === "hex4") {
      for (const model of list) {
        const variantMatches = [];
        for (const variant of model.variants) {
          const hit = parsed.kind === "pair"
            ? matchVariantByPair(model, variant, parsed.key, parsed.vid, parsed.pid)
            : matchVariantByHex4(model, variant, parsed.value);
          if (hit) {
            variantMatches.push({
              matchedId: hit.matchedId,
              matchType: hit.matchType,
              matchKind: parsed.kind,
              level: variant.level,
              levelLabel: resolveLevelLabel(variant.level, levelLabels),
              led: resolveLed(variant.level),
              transports: variant.transports.slice(),
              linux: variant.linux ? { ...variant.linux } : null,
              confirmedBy: variant.confirmedBy
                ? {
                  ...variant.confirmedBy,
                  ...(variant.confirmedBy.confirmedIds
                    ? { confirmedIds: variant.confirmedBy.confirmedIds.slice() }
                    : {}),
                }
                : null,
              note: variant.note,
            });
          }
        }
        if (variantMatches.length) {
          const primary = variantMatches[0];
          matches.push({
            id: model.id,
            name: model.name,
            fullName: model.fullName,
            brand: model.brand,
            kind: model.kind,
            page: model.page,
            level: primary.level,
            levelLabel: primary.levelLabel,
            led: primary.led,
            isReceiver: model.kind === "receiver",
            isSharedId: false,
            sharedReason: null,
            matchedId: primary.matchedId,
            matchType: primary.matchType,
            matchKind: parsed.kind,
            transports: primary.transports,
            linux: primary.linux,
            confirmedBy: primary.confirmedBy,
            note: primary.note,
            variantMatches,
          });
        }
      }
    } else if (parsed.kind === "text") {
      const q = parsed.normalized;
      if (q) {
        for (const model of list) {
          const hit =
            model.normName.includes(q) ||
            model.normFull.includes(q) ||
            model.normBrandName.includes(q) ||
            model.normAliases.some((a) => a.includes(q));
          if (hit) {
            const firstVariant = model.variants[0] || null;
            matches.push({
              id: model.id,
              name: model.name,
              fullName: model.fullName,
              brand: model.brand,
              kind: model.kind,
              page: model.page,
              level: model.level,
              levelLabel: resolveLevelLabel(model.level, levelLabels),
              led: resolveLed(model.level),
              isReceiver: model.kind === "receiver",
              isSharedId: false,
              sharedReason: null,
              matchedId: null,
              matchType: "text",
              matchKind: "text",
              transports: firstVariant ? firstVariant.transports.slice() : [],
              linux: firstVariant?.linux ? { ...firstVariant.linux } : null,
              confirmedBy: firstVariant?.confirmedBy ? { ...firstVariant.confirmedBy } : null,
              note: firstVariant?.note || null,
              variantMatches: [],
            });
          }
        }
      }
    }

    const isCollision = parsed.kind === "hex4" && matches.length > 1;
    const hasReceiver = matches.some((m) => m.isReceiver);
    const hasSharedNote = matches.some((m) => m.note && /shared by/i.test(m.note));
    const isSharedId = (parsed.kind !== "text" && matches.length > 1) || hasReceiver || hasSharedNote;

    let globalSharedReason = null;
    if (hasReceiver) {
      globalSharedReason = "A wireless receiver USB ID identifies the dongle itself, not the mouse or keyboard model paired to it.";
    } else if (isCollision) {
      globalSharedReason = "This 4-character product ID appears under multiple vendors. Enter the full VID:PID pair to tell them apart.";
    } else if (parsed.kind !== "text" && matches.length > 1) {
      globalSharedReason = "This hardware ID matches more than one catalog entry.";
    } else if (hasSharedNote) {
      globalSharedReason = "This hardware ID is marked as shared in the device catalog.";
    }

    for (const match of matches) {
      const noteShared = Boolean(match.note && /shared by/i.test(match.note));
      match.isSharedId = match.isReceiver || isCollision || (parsed.kind !== "text" && matches.length > 1) || noteShared;
      if (match.isReceiver) {
        match.sharedReason = "A wireless receiver USB ID identifies the dongle itself, not the mouse or keyboard model paired to it.";
      } else if (isCollision) {
        match.sharedReason = "This 4-character product ID appears under multiple vendors. Enter the full VID:PID pair to tell them apart.";
      } else if (parsed.kind !== "text" && matches.length > 1) {
        match.sharedReason = "This hardware ID matches more than one catalog entry.";
      } else if (noteShared) {
        match.sharedReason = "This hardware ID is marked as shared in the device catalog.";
      }
    }

    return {
      query: parsed,
      matches,
      isSharedId,
      isCollision,
      hasReceiver,
      sharedReason: globalSharedReason,
    };
  }

  // Helper for site/main.js .finder so both search boxes share one parser and matcher.
  function matchFinderEntry(entry, parsed) {
    if (!entry || !parsed) return { matched: false, variant: null };
    if (parsed.kind === "pair") {
      const variant = (entry.ids || []).find(([key]) => String(key).toLowerCase() === parsed.key) || null;
      return { matched: Boolean(variant), variant };
    }
    if (parsed.kind === "hex4") {
      const suffix = `:${parsed.value}`;
      const variant = (entry.ids || []).find(([key]) => {
        const lower = String(key).toLowerCase();
        return lower === parsed.value || lower.endsWith(suffix);
      }) || null;
      return { matched: Boolean(variant), variant };
    }
    if (parsed.kind === "text") {
      const q = parsed.normalized;
      if (!q) return { matched: false, variant: null };
      const matched =
        normText(entry.name).includes(q) ||
        String(entry.full || "").includes(q) ||
        (entry.aliases || []).some((a) => String(a).includes(q));
      return { matched, variant: null };
    }
    return { matched: false, variant: null };
  }

  return {
    LEVEL_META,
    normText,
    parseQuery,
    normalizeModel,
    matchCatalog,
    matchFinderEntry,
  };
});
