import { api } from "./api";

const NEW_YEAR_URLS = {
  coffee: "https://buymeacoffee.com/hexdump1",
  github: "https://github.com/hex-dump/perihub",
} as const;

export async function openNewYearLink(target: "coffee" | "github"): Promise<void> {
  await api.openSupportLink(NEW_YEAR_URLS[target]);
}

export function showLetter(node: HTMLDialogElement): () => void {
  const opener = document.activeElement;

  if (!node.open) {
    if (typeof node.showModal === "function") {
      try {
        node.showModal();
      } catch {
        node.setAttribute("open", "");
      }
    } else {
      node.setAttribute("open", "");
    }
  }

  node.querySelector<HTMLButtonElement>("button[data-continue]")?.focus();

  return () => {
    if (node.open) {
      if (typeof node.close === "function") {
        try {
          node.close();
        } catch {
          node.removeAttribute("open");
        }
      } else {
        node.removeAttribute("open");
      }
    }
    if (opener instanceof HTMLElement && opener.isConnected) {
      opener.focus();
    }
  };
}
