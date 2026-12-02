# main::native_notifications

main initializes optional NativePush after plugin construction, before capability snapshot/fallback/auth middleware. Separate private-store failure leaves other FORGE functions intact. Starts APNs queue worker and public attention/Echo/Telegram/VK/Bitrix event subscribers only for available plugins. Merges paired-auth native routes and adds additive nativePush capability availability. Original web-push worker and plugin HostApi boundaries remain unchanged. No server restart or config mutation is performed by development checks.
