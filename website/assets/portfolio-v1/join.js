async function showProfile() {
  try {
    const response = await fetch("/network/current/checkpoint.json", {
      cache: "no-store",
    });
    if (!response.ok) return;
    const profile = await response.json();
    if (
      profile.network_id !== "dainet-open-testnet-1" ||
      !Number.isSafeInteger(profile.height) ||
      profile.height < 0 ||
      !/^[a-f0-9]{64}$/.test(profile.profile_fingerprint) ||
      !(Date.parse(profile.expires_utc) > Date.now())
    )
      return;

    document.getElementById("checkpoint").textContent =
      "Checkpoint " + profile.height;
    document.getElementById("pin").textContent = profile.profile_fingerprint;
    document.getElementById("join-download").href =
      "/network/" + profile.height + "/desktop-join.json";
    const button = document.getElementById("copy");
    if (navigator.clipboard) {
      button.hidden = false;
      button.addEventListener("click", async () => {
        try {
          await navigator.clipboard.writeText(profile.profile_fingerprint);
          button.textContent = "Copied";
          document.getElementById("copy-status").textContent =
            "Profile fingerprint copied.";
        } catch {
          document.getElementById("copy-status").textContent =
            "Select and copy the fingerprint below.";
          const range = document.createRange();
          range.selectNodeContents(document.getElementById("pin"));
          const selection = window.getSelection();
          selection.removeAllRanges();
          selection.addRange(range);
        }
      });
    }
    document.getElementById("profile").hidden = false;
  } catch {
    // The operator page remains available when checkpoint metadata cannot be loaded.
  }
}
showProfile();
