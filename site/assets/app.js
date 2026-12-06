(function () {
  const header = document.querySelector(".site-header");
  const onScroll = () => header && header.classList.toggle("scrolled", window.scrollY > 8);
  onScroll();
  window.addEventListener("scroll", onScroll, { passive: true });

  // Interactive screenshot showcase tabs
  const tabs = Array.from(document.querySelectorAll("[data-shot-tab]"));
  const panels = Array.from(document.querySelectorAll("[data-shot-panel]"));
  const rawLink = document.querySelector("[data-shot-raw]");

  const activate = (id) => {
    tabs.forEach((btn) => {
      btn.setAttribute("aria-selected", btn.dataset.shotTab === id ? "true" : "false");
    });
    panels.forEach((panel) => {
      const active = panel.dataset.shotPanel === id;
      panel.hidden = !active;
      if (active && rawLink && panel.dataset.shotHref) {
        rawLink.href = panel.dataset.shotHref;
      }
    });
  };

  tabs.forEach((btn) => {
    btn.addEventListener("click", () => activate(btn.dataset.shotTab));
  });

  // Copy code snippet
  document.querySelectorAll("[data-copy]").forEach((button) => {
    button.addEventListener("click", async () => {
      const target = document.querySelector(button.dataset.copy);
      if (!target) return;
      const original = button.textContent;
      try {
        await navigator.clipboard.writeText(target.innerText.trim());
        button.textContent = button.dataset.copied || "Copied";
      } catch {
        button.textContent = button.dataset.failed || "Failed";
      }
      window.setTimeout(() => {
        button.textContent = original;
      }, 1400);
    });
  });
})();
