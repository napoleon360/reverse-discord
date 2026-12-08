import { derived } from "svelte/store";
import { motion } from "./avatarMotion";
import { profileLook, profileStill } from "./cosmeticIds";
import { display } from "./displayPrefs";

export const profileFrozen = derived([profileLook, motion, display], ([look, avatar, prefs]) =>
  profileStill(look, avatar.reduced || prefs.accessibility.reducedMotion),
);

export const motionFollowsSystem = derived([motion, display], ([avatar, prefs]) =>
  avatar.reduced || prefs.accessibility.reducedMotion,
);
