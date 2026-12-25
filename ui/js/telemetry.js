import { byId, setText } from "./dom.js";
import { percent } from "./format.js";

export function createTelemetry(app) {
  function model() {
    const { settings, has_key: online } = app.data;
    if (settings.prefer_local) return settings.ollama_model;
    return online ? settings.gemini_model : "not set up";
  }

  return {
    draw() {
      const { system, phones } = app.data;
      setText(byId("tel-cpu"), percent(system.cpu));
      setText(byId("tel-ram"), percent(system.ram));
      byId("tel-battery-row").hidden = system.battery === null;
      setText(byId("tel-battery"), system.battery === null ? "" : percent(system.battery));
      for (const id of ["tel-bolt", "tel-charging"]) byId(id).toggleAttribute("hidden", !system.charging);
      byId("tel-battery-row").title = system.charging ? "Battery, charging" : "Battery";
      setText(byId("tel-model"), model());
      byId("tel-model").title = model();
      const linked = phones.devices.filter((device) => device.connected);
      byId("tel-phone-row").hidden = !linked.length;
      setText(byId("tel-phone"), linked.length === 1 ? linked[0].name : `${linked.length} linked`);
      byId("tel-game-row").hidden = !system.gaming;
    },
  };
}
