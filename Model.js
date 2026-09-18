function parseStatus(raw) {
  try {
    var value = JSON.parse(String(raw || ""))
    if (!value || value.schema_version !== 1 || !value.device)
      return { ok: false, error: "Unsupported status response" }
    return { ok: true, value: value, error: "" }
  } catch (error) {
    return { ok: false, error: "Invalid status response" }
  }
}

function capability(status, name) {
  if (!status || !status[name]) return null
  var item = status[name]
  return item.available && item.value ? item.value : null
}

function capabilityError(status, name) {
  if (!status || !status[name] || status[name].available) return ""
  return String(status[name].error || "Unavailable")
}

function firstError(status) {
  var names = ["battery_health", "power", "fans", "display", "preferences", "power_source"]
  for (var i = 0; i < names.length; i++) {
    var error = capabilityError(status, names[i])
    if (error !== "") return error
  }
  return ""
}

function deviceAccess(status) {
  if (!status || !status.device) return ""
  return String(status.device.access || "")
}

function readyCapabilityError(status) {
  if (deviceAccess(status) !== "ready") return ""
  return firstError(status)
}

function hardwareUnavailableMessage(status) {
  var access = deviceAccess(status)
  if (!status || !status.device || access === "ready") return ""
  if (access === "permission_denied")
    return "Reinstall the omarchy-razer-blade package to restore hardware access."
  return "The supported Razer Blade is not available."
}

function heroState(busy, actionKind, loading, status, visibleError, deviceAccessValue) {
  if (busy)
    return actionKind === "reconcile" ? "APPLYING POWER PREFERENCES" : "APPLYING"
  if (loading && !status)
    return "READING HARDWARE"
  if (visibleError !== "")
    return "NEEDS ATTENTION"
  if (deviceAccessValue === "permission_denied")
    return "DEVICE ACCESS NEEDED"
  if (deviceAccessValue !== "ready")
    return "NOT CONNECTED"
  return ""
}

function titleCase(value) {
  var text = String(value || "")
  return text.length ? text.charAt(0).toUpperCase() + text.slice(1) : "Unknown"
}

function powerMode(power) {
  if (!power) return ""
  var cpu = String(power.cpu || "")
  var gpu = String(power.gpu || "")
  return cpu === gpu ? cpu : "mixed"
}

function shouldRecoverCharge(onBattery, charge, battery, pendingChargeState, dischargingState) {
  return !onBattery && !!charge && charge.enabled && !!battery && battery.isPresent
    && (battery.state === pendingChargeState || battery.state === dischargingState)
    && isFinite(battery.percentage)
    && battery.percentage >= 0 && battery.percentage * 100 + 1 < charge.threshold
}
