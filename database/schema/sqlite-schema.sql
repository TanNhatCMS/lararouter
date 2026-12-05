CREATE TABLE `migrations`(
  `id` integer primary key autoincrement not null,
  `migration` varchar not null,
  `batch` integer not null
);
CREATE TABLE `users`(
  `id` integer primary key autoincrement not null,
  `name` varchar not null,
  `email` varchar not null,
  `email_verified_at` datetime null,
  `password` varchar not null,
  `remember_token` varchar null,
  `is_admin` tinyint(1) not null default 0,
  `created_at` datetime null,
  `updated_at` datetime null
);
CREATE UNIQUE INDEX `users_email_unique` on `users`(`email`);
CREATE TABLE `sessions`(
  `id` varchar not null,
  `user_id` integer null,
  `ip_address` varchar null,
  `user_agent` text null,
  `payload` text not null,
  `last_activity` datetime not null,
  primary key(`id`)
);
CREATE INDEX `sessions_user_id_index` on `sessions`(`user_id`);
CREATE INDEX `sessions_last_activity_index` on `sessions`(`last_activity`);
CREATE TABLE `cache`(
  `key` varchar not null,
  `value` text not null,
  `expiration` datetime not null,
  primary key(`key`)
);
CREATE INDEX `cache_expiration_index` on `cache`(`expiration`);
CREATE TABLE `cache_locks`(
  `key` varchar not null,
  `owner` varchar not null,
  `expiration` datetime not null,
  primary key(`key`)
);
CREATE INDEX `cache_locks_expiration_index` on `cache_locks`(`expiration`);
CREATE TABLE `jobs`(
  `id` integer primary key autoincrement not null,
  `queue` varchar not null,
  `payload` text not null,
  `attempts` integer not null default 0,
  `reserved_at` datetime null,
  `available_at` datetime not null,
  `created_at` datetime not null
);
CREATE INDEX `jobs_queue_index` on `jobs`(`queue`);
CREATE TABLE `failed_jobs`(
  `id` integer primary key autoincrement not null,
  `job_id` varchar not null,
  `connection` varchar not null,
  `queue` varchar not null,
  `payload` text not null,
  `error` text not null,
  `failed_at` datetime not null
);
CREATE UNIQUE INDEX `failed_jobs_job_id_unique` on `failed_jobs`(`job_id`);
CREATE INDEX `failed_jobs_connection_queue_failed_at_index` on `failed_jobs`(
  `connection`,
  `queue`,
  `failed_at`
);
CREATE TABLE `job_batches`(
  `id` varchar not null,
  `name` varchar null,
  `total_jobs` integer not null,
  `pending_jobs` integer not null,
  `failed_jobs` integer not null,
  `options` text not null,
  `created_at` datetime not null,
  `cancelled_at` datetime null,
  `finished_at` datetime null,
  primary key(`id`)
);
CREATE TABLE `job_batch_jobs`(
  `batch_id` varchar not null,
  `job_id` varchar not null,
  `status` varchar not null,
  primary key(`batch_id`, `job_id`)
);
CREATE TABLE `_meta`(
  `key` varchar not null,
  `value` text not null,
  primary key(`key`)
);
CREATE TABLE `settings`(
  `id` integer not null,
  `data` text not null,
  primary key(`id`)
);
CREATE TABLE `providerConnections`(
  `id` varchar not null,
  `provider` varchar not null,
  `authType` varchar not null,
  `name` varchar null,
  `email` varchar null,
  `priority` integer not null default 0,
  `isActive` tinyint(1) not null default 1,
  `data` text not null,
  `lastUsedAt` datetime null,
  `consecutiveUseCount` integer not null default 0,
  `createdAt` datetime not null,
  `updatedAt` datetime not null,
  primary key(`id`)
);
CREATE INDEX `providerconnections_provider_index` on `providerConnections`(
  `provider`
);
CREATE INDEX `providerconnections_priority_index` on `providerConnections`(
  `priority`
);
CREATE INDEX `providerconnections_isactive_index` on `providerConnections`(
  `isActive`
);
CREATE TABLE `providerNodes`(
  `id` varchar not null,
  `type` varchar null,
  `name` varchar null,
  `data` text not null,
  `createdAt` datetime not null,
  `updatedAt` datetime not null,
  primary key(`id`)
);
CREATE INDEX `providernodes_type_index` on `providerNodes`(`type`);
CREATE TABLE `proxyPools`(
  `id` varchar not null,
  `isActive` tinyint(1) not null default 1,
  `testStatus` varchar null,
  `data` text not null,
  `createdAt` datetime not null,
  `updatedAt` datetime not null,
  primary key(`id`)
);
CREATE INDEX `proxypools_isactive_index` on `proxyPools`(`isActive`);
CREATE INDEX `proxypools_teststatus_index` on `proxyPools`(`testStatus`);
CREATE TABLE `apiKeys`(
  `id` varchar not null,
  `key` varchar not null,
  `name` varchar null,
  `machineId` varchar null,
  `isActive` tinyint(1) not null default 1,
  `accessRestricted` tinyint(1) not null default 0,
  `accessAllow` text null,
  `createdAt` datetime not null,
  primary key(`id`)
);
CREATE UNIQUE INDEX `apikeys_key_unique` on `apiKeys`(`key`);
CREATE INDEX `apikeys_key_index` on `apiKeys`(`key`);
CREATE TABLE `combos`(
  `id` varchar not null,
  `name` varchar not null,
  `kind` varchar null,
  `models` text not null,
  `createdAt` datetime not null,
  `updatedAt` datetime not null,
  primary key(`id`)
);
CREATE UNIQUE INDEX `combos_name_unique` on `combos`(`name`);
CREATE INDEX `combos_name_index` on `combos`(`name`);
CREATE TABLE `kv`(
  `id` integer primary key autoincrement not null,
  `scope` varchar not null,
  `key` varchar not null,
  `value` text not null,
  `created_at` datetime null,
  `updated_at` datetime null
);
CREATE INDEX `kv_scope_index` on `kv`(`scope`);
CREATE TABLE `usageHistory`(
  `id` integer primary key autoincrement not null,
  `timestamp` datetime not null,
  `provider` varchar null,
  `model` varchar null,
  `connectionId` varchar null,
  `apiKey` varchar null,
  `endpoint` varchar null,
  `promptTokens` integer not null default 0,
  `completionTokens` integer not null default 0,
  `cost` double not null default 0,
  `status` varchar null,
  `tokens` text null,
  `meta` text null
);
CREATE INDEX `usagehistory_timestamp_index` on `usageHistory`(`timestamp`);
CREATE INDEX `usagehistory_provider_index` on `usageHistory`(`provider`);
CREATE INDEX `usagehistory_model_index` on `usageHistory`(`model`);
CREATE INDEX `usagehistory_connectionid_index` on `usageHistory`(
  `connectionId`
);
CREATE TABLE `usageDaily`(
  `id` integer primary key autoincrement not null,
  `dateKey` varchar not null,
  `data` text not null
);
CREATE UNIQUE INDEX `usagedaily_datekey_unique` on `usageDaily`(`dateKey`);
CREATE TABLE `requestDetails`(
  `id` varchar not null,
  `timestamp` datetime not null,
  `provider` varchar null,
  `model` varchar null,
  `connectionId` varchar null,
  `status` varchar null,
  `data` text not null,
  primary key(`id`)
);
CREATE INDEX `requestdetails_timestamp_index` on `requestDetails`(`timestamp`);
CREATE INDEX `requestdetails_provider_index` on `requestDetails`(`provider`);
CREATE INDEX `requestdetails_model_index` on `requestDetails`(`model`);
CREATE INDEX `requestdetails_connectionid_index` on `requestDetails`(
  `connectionId`
);
CREATE TABLE `refresh_tokens`(
  `id` integer primary key autoincrement not null,
  `user_id` integer not null,
  `jti_hash` varchar not null,
  `sid` varchar not null,
  `expires_at` datetime not null,
  `revoked_at` datetime null,
  `created_at` datetime null,
  `updated_at` datetime null
);
CREATE INDEX `refresh_tokens_user_id_index` on `refresh_tokens`(`user_id`);
CREATE UNIQUE INDEX `refresh_tokens_jti_hash_unique` on `refresh_tokens`(
  `jti_hash`
);
CREATE INDEX `refresh_tokens_sid_index` on `refresh_tokens`(`sid`);
CREATE TABLE `jwt_blacklist`(
  `id` integer primary key autoincrement not null,
  `jti` varchar not null,
  `user_id` integer not null,
  `expires_at` datetime not null,
  `created_at` datetime null,
  `updated_at` datetime null
);
CREATE UNIQUE INDEX `jwt_blacklist_jti_unique` on `jwt_blacklist`(`jti`);

INSERT INTO migrations VALUES(1,'0001_01_01_000000_create_users_table',1);
INSERT INTO migrations VALUES(2,'0001_01_01_000001_create_cache_table',1);
INSERT INTO migrations VALUES(3,'0001_01_01_000002_create_jobs_table',1);
INSERT INTO migrations VALUES(4,'2026_12_03_000001_create_router_core_tables',1);
INSERT INTO migrations VALUES(5,'2026_12_03_000002_create_usage_and_auth_tables',1);
