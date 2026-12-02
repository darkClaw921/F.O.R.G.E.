# initMobile

Idempotent entry point for optional mobile PWA support, with no arguments. It marks body .pwa-active and invokes initKeyboardViewport, initAppBadge and initOnlineBanner through safe(), so a platform API failure cannot prevent the remaining helpers. Uses core state/terminal resizing plus the PWA stylesheet and browser events. Does not create toolbar controls or initialize Screen Wake Lock after removal of the user-selected sun button. Called only by the opt-in PWA bootstrap; existing keyboard, badge, feature guard and isolation checks remain green.
