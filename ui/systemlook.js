// "Match my system" (Linux): the look that all apps share, from the native side (system_look.rs).
// It lies over your own settings while they are drawn and is never written into them, so your own
// look is back as it was the moment the switch is off or the service is gone.

/** The shared values in use now, under our own names, or null. Never in a private window. */
export function sharedLook(state) {
  return (state.settings?.matchSystem === true && !state.private && state.systemLook?.look) || null;
}

/** The settings as they are drawn now. Only for drawing: `state.settings` is what gets saved. */
export function shownSettings(state) {
  const shared = sharedLook(state);
  return shared ? { ...state.settings, ...shared, sharedAccent: shared.accent || '' } : state.settings;
}
