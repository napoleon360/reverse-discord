UPDATE channels
SET adult_until = COALESCE((
    SELECT MAX(a.id) FROM audit_logs a
    WHERE a.guild_id = channels.guild_id
      AND a.target_id = channels.id
      AND a.action_type = 'channel_update'
      AND CASE WHEN json_valid(a.changes_json)
              THEN COALESCE(json_extract(a.changes_json, '$.old.nsfw'), 0) = 1
                  AND COALESCE(json_extract(a.changes_json, '$.new.nsfw'), 0) = 0
              ELSE 0
          END
), 0)
WHERE nsfw = 0 AND adult_until = 0;

CREATE TRIGGER messages_never_enter_an_erased_room BEFORE INSERT ON messages
WHEN EXISTS (SELECT 1 FROM channels WHERE id = NEW.channel_id AND guild_id = 0)
BEGIN
    SELECT RAISE(ABORT, 'this room is being erased');
END;
