# native_push::Request

Internal non-Debug transport request contains the environment/reload-scoped HTTP2 connection pool, fixed Apple endpoint URL with private token, JWT authorization, topic, stable collapse/APNs IDs, bounded payload and fixed expiration. Never serialize/log this carrier. APNs expiration is derived once from event createdAt+2hours and remains stable across retries instead of extending old alerts. Http2Transport builds headers only on the scoped client, disables redirects/proxies and never formats reqwest errors.
