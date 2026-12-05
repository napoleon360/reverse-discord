UPDATE users
SET presence_status = (SELECT afk.previous_status FROM user_afk afk WHERE afk.user_id = users.id)
WHERE presence_status = 'idle'
  AND id IN (
    SELECT user_id FROM user_afk
    WHERE previous_status IN ('online', 'dnd', 'offline')
  );

DROP INDEX IF EXISTS idx_user_afk_mentions_created;

DROP TABLE IF EXISTS user_afk_mentions;

DROP TABLE IF EXISTS user_afk;

DROP TABLE IF EXISTS user_voice_stats;

UPDATE instance_settings SET key = 'instance_ai_enabled' WHERE key = 'companion_ai_enabled';

UPDATE instance_settings SET key = 'instance_ai_endpoint' WHERE key = 'companion_ai_endpoint';

UPDATE instance_settings SET key = 'instance_ai_model' WHERE key = 'companion_ai_model';

UPDATE applications
SET description = 'Bot officiel de l’instance : aide, absences, minuteurs, modération et outils du serveur.'
WHERE description = 'Bot officiel de l’instance : commandes, compagnon, modération et outils du serveur.'
  AND id IN (
    SELECT CAST(value AS INTEGER) FROM instance_settings WHERE key = 'official_bot_application_id'
  );
