UPDATE channel_overwrites
SET deny_bits = deny_bits | 16777216
WHERE target_kind = 'role'
  AND (deny_bits & 3) <> 0
  AND (allow_bits & 16777216) = 0
  AND target_id = (SELECT c.guild_id FROM channels c WHERE c.id = channel_overwrites.channel_id);
