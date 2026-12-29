<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import { onDestroy, onMount } from "svelte";
  import { PRIVACY_POLICY_MAX, REPORT_STATUSES, RETENTION_DAYS_MAX, request } from "../lib/apiAll";
  import { ApiError, idSegment } from "../lib/api";
  import type {
    AdminGuild,
    AdminOverview,
    AdminUser,
    AdminUserPatch,
    Id,
    InstanceInvite,
    InstancePrivacy,
    InstanceSettings,
    InstanceSettingsPatch,
    RegistrationMode,
    Report,
    ReportStatus,
  } from "../lib/apiAll";
  import { formatDuration } from "../lib/duration";
  import { displayName, formatBytes, formatDate } from "../lib/format";
  import { app } from "../lib/store";
  import { backupInstance, createAdminInvite, deleteAdminGuild, fetchInstancePrivacy, purgeInstance, resetAdminUserPassword, revokeAdminInvite, revokeAdminUserSessions, updateAdminUser } from "../lib/lateActions";
  import { fetchAdminGuilds, fetchAdminInvites, fetchAdminOverview, fetchAdminReports, fetchAdminSettings, fetchAdminUsers, saveAdminPrivacy, saveAdminSettings } from "../lib/guildActions";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";
  import SpoilerQuote from "./SpoilerQuote.svelte";

  type Props = { onclose: () => void; onsecurity: () => void };

  type SecurityEntry = {
    id: number;
    created_at: number;
    user_id: Id | null;
    ip_addr: string | null;
    user_agent: string | null;
    method: string;
    route: string;
    status: number;
    outcome: "allowed" | "denied" | "host";
  };

  type Parsed = { ok: true; value: number | null } | { ok: false };

  type RowMessage = { text: string; error: boolean };

  type RetentionKey =
    | "message_retention_days"
    | "attachment_retention_days"
    | "audit_log_retention_days";

  type RetentionDraft = { unlimited: boolean; days: string };

  type RetentionField = { key: RetentionKey; label: string; testid: string };

  const USER_PAGE = 50;
  const SEARCH_DELAY_MS = 250;
  const PASSWORD_MIN = 12;
  const SECURITY_SHOWN = 20;
  const OUTCOME_LABELS: Record<SecurityEntry["outcome"], string> = {
    allowed: "Action",
    denied: "Refus",
    host: "Hôte",
  };
  const PASSWORD_MAX = 128;
  const MODES: readonly RegistrationMode[] = ["open", "invite_only", "closed"];
  const MODE_LABELS: Record<RegistrationMode, string> = {
    open: "Ouvertes à tous",
    invite_only: "Sur invitation",
    closed: "Fermées",
  };
  const STATUS_LABELS: Record<ReportStatus, string> = {
    open: "Ouvert",
    resolved: "Résolu",
    dismissed: "Rejeté",
  };
  const INVITE_LIFETIMES: ReadonlyArray<{ label: string; seconds: number }> = [
    { label: "Jamais", seconds: 0 },
    { label: "1 heure", seconds: 3_600 },
    { label: "1 jour", seconds: 86_400 },
    { label: "7 jours", seconds: 604_800 },
    { label: "30 jours", seconds: 2_592_000 },
  ];
  const RETENTION_FIELDS: readonly RetentionField[] = [
    { key: "message_retention_days", label: "Conservation des messages", testid: "admin-retention-messages" },
    { key: "attachment_retention_days", label: "Conservation des fichiers", testid: "admin-retention-attachments" },
    {
      key: "audit_log_retention_days",
      label: "Conservation du journal d'audit",
      testid: "admin-retention-audit",
    },
  ];
  const RETENTION_INVALID = `Durées de conservation : un nombre entier de 1 à ${RETENTION_DAYS_MAX} jours, ou « Illimitée ».`;
  const POLICY_LIMIT = PRIVACY_POLICY_MAX.toLocaleString("fr-FR");

  let { onclose, onsecurity }: Props = $props();

  let overview = $state<AdminOverview | null>(null);
  let settings = $state<InstanceSettings | null>(null);
  let invites = $state<InstanceInvite[]>([]);
  let users = $state<AdminUser[]>([]);
  let guilds = $state<AdminGuild[]>([]);
  let reports = $state<Report[]>([]);
  let refreshing = $state(false);
  let panelError = $state<string | null>(null);

  let draftMode = $state<RegistrationMode>("open");
  let draftQuota = $state("");
  let draftInstanceQuota = $state("");
  let draftMaxFile = $state("");
  let hostCeiling = $state<number | null>(null);
  let draftMaxGuilds = $state("");
  let draftRetention = $state("");
  let draftLinkPreviews = $state(true);
  let settingsBusy = $state(false);
  let settingsSaved = $state<string | null>(null);
  let settingsError = $state<string | null>(null);
  let retentionDrafts = $state<Record<RetentionKey, RetentionDraft>>({
    message_retention_days: { unlimited: true, days: "" },
    attachment_retention_days: { unlimited: true, days: "" },
    audit_log_retention_days: { unlimited: true, days: "" },
  });

  let privacy = $state<InstancePrivacy | null>(null);
  let privacyDraft = $state("");
  let privacyBusy = $state(false);
  let privacySaved = $state<string | null>(null);
  let privacyError = $state<string | null>(null);
  let privacyLoadError = $state<string | null>(null);

  let inviteUses = $state("");
  let inviteTtl = $state(0);
  let inviteBusy = $state(false);
  let inviteError = $state<string | null>(null);
  let createdCode = $state<string | null>(null);

  let userQuery = $state("");
  let usersLoading = $state(false);
  let usersComplete = $state(true);
  let userBusyId = $state<Id | null>(null);
  let rowMessages = $state<Record<Id, RowMessage>>({});
  let passwordResults = $state<Record<Id, RowMessage>>({});
  let quotaDrafts = $state<Record<Id, string>>({});
  let passwordDrafts = $state<Record<Id, string>>({});
  let searchTimer: ReturnType<typeof setTimeout> | null = null;
  let userEpoch = 0;

  let confirmingGuild = $state<Id | null>(null);
  let guildBusyId = $state<Id | null>(null);
  let guildErrors = $state<Record<Id, string>>({});
  let tagNotices = $state<Record<Id, string>>({});
  let confirmingTag = $state<Id | null>(null);

  let reportStatus = $state<ReportStatus | null>("open");
  let reportsError = $state<string | null>(null);

  let maintenanceBusy = $state(false);
  let maintenanceResult = $state<string | null>(null);
  let maintenanceError = $state<string | null>(null);

  const selfId = $derived($app.user?.id ?? null);
  const privacyLength = $derived(Array.from(privacyDraft).length);
  const privacyOver = $derived(privacyLength > PRIVACY_POLICY_MAX);

  const gated = $derived($app.account !== null && $app.account.totp_enabled !== true);
  let securityLog = $state<SecurityEntry[]>([]);

  async function refreshSecurityLog(): Promise<string | null> {
    try {
      const entries = await request<SecurityEntry[]>("GET", "/admin/security-log");
      securityLog = entries.slice(0, SECURITY_SHOWN);
      return null;
    } catch {
      return "Journal de sécurité indisponible.";
    }
  }

  onMount(() => {
    if (!gated) {
      void refreshAll();
    }
    request<{ ceiling_bytes: number }>("GET", "/uploads/limits").then(
      (limits) => (hostCeiling = limits.ceiling_bytes),
      () => (hostCeiling = null),
    );
  });

  onDestroy(() => {
    if (searchTimer !== null) {
      clearTimeout(searchTimer);
    }
  });

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }

  function plural(count: number, word: string): string {
    const shown = count > 1 ? word.split(" ").map((part) => `${part}s`).join(" ") : word;
    return `${count} ${shown}`;
  }

  function parseCount(raw: string, optional: boolean): Parsed {
    const trimmed = raw.replace(/\s+/g, "");
    if (trimmed === "") {
      return optional ? { ok: true, value: null } : { ok: false };
    }
    return /^\d{1,15}$/.test(trimmed) ? { ok: true, value: Number(trimmed) } : { ok: false };
  }

  function retentionDraft(days: number | null): RetentionDraft {
    return days === null ? { unlimited: true, days: "" } : { unlimited: false, days: String(days) };
  }

  function fillSettings(loaded: InstanceSettings): void {
    const known: InstanceSettings = {
      ...loaded,
      message_retention_days: loaded.message_retention_days ?? null,
      attachment_retention_days: loaded.attachment_retention_days ?? null,
      audit_log_retention_days: loaded.audit_log_retention_days ?? null,
      instance_storage_quota_bytes: loaded.instance_storage_quota_bytes ?? null,
    };
    settings = known;
    draftMode = known.registration_mode;
    draftQuota = known.default_storage_quota_bytes === null ? "" : String(known.default_storage_quota_bytes);
    draftInstanceQuota =
      known.instance_storage_quota_bytes === null || known.instance_storage_quota_bytes === undefined
        ? ""
        : String(known.instance_storage_quota_bytes);
    draftMaxFile = String(known.max_file_bytes);
    draftMaxGuilds = known.max_guilds_per_user === null ? "" : String(known.max_guilds_per_user);
    draftRetention = String(known.pending_upload_retention_hours);
    draftLinkPreviews = known.link_previews_enabled !== false;
    retentionDrafts = {
      message_retention_days: retentionDraft(known.message_retention_days),
      attachment_retention_days: retentionDraft(known.attachment_retention_days),
      audit_log_retention_days: retentionDraft(known.audit_log_retention_days),
    };
  }

  function parseRetention(draft: RetentionDraft): Parsed {
    const trimmed = draft.days.replace(/\s+/g, "");
    if (draft.unlimited || trimmed === "") {
      return { ok: true, value: null };
    }
    if (!/^\d{1,4}$/.test(trimmed)) {
      return { ok: false };
    }
    const days = Number(trimmed);
    return days >= 1 && days <= RETENTION_DAYS_MAX ? { ok: true, value: days } : { ok: false };
  }

  function fillPrivacy(loaded: InstancePrivacy): void {
    privacy = loaded;
    privacyDraft = loaded.policy;
  }

  async function refreshPrivacy(): Promise<null> {
    const outcome = await fetchInstancePrivacy($app.baseUrl);
    if (outcome.ok) {
      fillPrivacy(outcome.value);
      privacyLoadError = null;
    } else {
      privacyLoadError = outcome.error;
    }
    return null;
  }

  async function savePrivacy(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (privacyBusy || privacyOver) {
      return;
    }
    privacySaved = null;
    privacyError = null;
    privacyBusy = true;
    const outcome = await saveAdminPrivacy(privacyDraft);
    privacyBusy = false;
    if (outcome.ok) {
      fillPrivacy(outcome.value);
      privacySaved =
        outcome.value.policy.trim() === ""
          ? "Texte vidé : la fenêtre affiche le texte par défaut."
          : "Texte de confidentialité enregistré.";
    } else {
      privacyError = outcome.error;
    }
  }

  async function refreshOverview(): Promise<string | null> {
    const outcome = await fetchAdminOverview();
    if (outcome.ok) {
      overview = outcome.value;
      return null;
    }
    return outcome.error;
  }

  async function refreshSettings(): Promise<string | null> {
    const outcome = await fetchAdminSettings();
    if (outcome.ok) {
      fillSettings(outcome.value);
      return null;
    }
    return outcome.error;
  }

  async function refreshInvites(): Promise<string | null> {
    const outcome = await fetchAdminInvites();
    if (outcome.ok) {
      invites = outcome.value;
      return null;
    }
    return outcome.error;
  }

  async function refreshGuilds(): Promise<string | null> {
    const outcome = await fetchAdminGuilds();
    if (outcome.ok) {
      guilds = outcome.value;
      return null;
    }
    return outcome.error;
  }

  async function refreshReports(): Promise<string | null> {
    const status = reportStatus;
    const outcome = await fetchAdminReports(status);
    if (status !== reportStatus) {
      return null;
    }
    if (outcome.ok) {
      reports = outcome.value;
      reportsError = null;
      return null;
    }
    reportsError = outcome.error;
    return outcome.error;
  }

  async function loadUsers(reset: boolean): Promise<string | null> {
    userEpoch += 1;
    const epoch = userEpoch;
    const offset = reset ? 0 : users.length;
    usersLoading = true;
    const outcome = await fetchAdminUsers(userQuery, offset, USER_PAGE);
    if (epoch !== userEpoch) {
      return null;
    }
    usersLoading = false;
    if (!outcome.ok) {
      return outcome.error;
    }
    const known = reset ? [] : users;
    const fresh = outcome.value.filter((entry) => !known.some((existing) => existing.user.id === entry.user.id));
    users = [...known, ...fresh];
    usersComplete = outcome.value.length < USER_PAGE;
    return null;
  }

  async function refreshAll(): Promise<void> {
    if (refreshing) {
      return;
    }
    refreshing = true;
    const failures = await Promise.all([
      refreshOverview(),
      refreshSettings(),
      refreshPrivacy(),
      refreshInvites(),
      loadUsers(true),
      refreshGuilds(),
      refreshReports(),
      refreshSecurityLog(),
    ]);
    refreshing = false;
    panelError = failures.find((failure) => failure !== null) ?? null;
  }

  async function saveSettings(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (settings === null || settingsBusy) {
      return;
    }
    settingsSaved = null;
    settingsError = null;
    const quota = parseCount(draftQuota, true);
    const instanceQuota = parseCount(draftInstanceQuota, true);
    const maxFile = parseCount(draftMaxFile, false);
    const maxGuilds = parseCount(draftMaxGuilds, true);
    const retention = parseCount(draftRetention, false);
    if (!quota.ok || !instanceQuota.ok || !maxFile.ok || !maxGuilds.ok || !retention.ok) {
      settingsError = "Saisissez des nombres entiers positifs (laissez vide pour « illimité »).";
      return;
    }
    const patch: InstanceSettingsPatch = {};
    for (const field of RETENTION_FIELDS) {
      const days = parseRetention(retentionDrafts[field.key]);
      if (!days.ok) {
        settingsError = RETENTION_INVALID;
        return;
      }
      if (days.value !== settings[field.key]) {
        patch[field.key] = days.value;
      }
    }
    if (draftMode !== settings.registration_mode) {
      patch.registration_mode = draftMode;
    }
    if (quota.value !== settings.default_storage_quota_bytes) {
      patch.default_storage_quota_bytes = quota.value;
    }
    if (instanceQuota.value !== (settings.instance_storage_quota_bytes ?? null)) {
      patch.instance_storage_quota_bytes = instanceQuota.value;
    }
    if (maxFile.value !== null && maxFile.value !== settings.max_file_bytes) {
      patch.max_file_bytes = maxFile.value;
    }
    if (maxGuilds.value !== settings.max_guilds_per_user) {
      patch.max_guilds_per_user = maxGuilds.value;
    }
    if (retention.value !== null && retention.value !== settings.pending_upload_retention_hours) {
      patch.pending_upload_retention_hours = retention.value;
    }
    if (draftLinkPreviews !== (settings.link_previews_enabled !== false)) {
      patch.link_previews_enabled = draftLinkPreviews;
    }
    if (Object.keys(patch).length === 0) {
      settingsSaved = "Aucune modification à enregistrer.";
      return;
    }
    settingsBusy = true;
    const outcome = await saveAdminSettings(patch);
    settingsBusy = false;
    if (outcome.ok) {
      fillSettings(outcome.value);
      settingsSaved = "Réglages enregistrés.";
      void refreshOverview();
    } else {
      settingsError = outcome.error;
    }
  }

  async function createInvite(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (inviteBusy) {
      return;
    }
    inviteError = null;
    const uses = parseCount(inviteUses, true);
    if (!uses.ok || uses.value === 0) {
      inviteError = "Le nombre d'utilisations doit être un entier positif, ou vide pour « illimité ».";
      return;
    }
    inviteBusy = true;
    const outcome = await createAdminInvite({
      maxUses: uses.value ?? undefined,
      ttlSecs: inviteTtl === 0 ? undefined : inviteTtl,
    });
    inviteBusy = false;
    if (outcome.ok) {
      const created = outcome.value;
      invites = [created, ...invites.filter((entry) => entry.code !== created.code)];
      createdCode = created.code;
      inviteUses = "";
    } else {
      inviteError = outcome.error;
    }
  }

  async function revokeInvite(code: string): Promise<void> {
    if (inviteBusy) {
      return;
    }
    inviteBusy = true;
    inviteError = null;
    const outcome = await revokeAdminInvite(code);
    inviteBusy = false;
    if (outcome.ok) {
      invites = invites.filter((entry) => entry.code !== code);
      if (createdCode === code) {
        createdCode = null;
      }
    } else {
      inviteError = outcome.error;
    }
  }

  function inviteUsage(invite: InstanceInvite): string {
    const limit = invite.max_uses === null ? "illimitées" : String(invite.max_uses);
    const expiry =
      invite.expires_at === null ? "n'expire pas" : `expire le ${formatDate(invite.expires_at)}`;
    return `${plural(invite.uses, "utilisation")} sur ${limit} · ${expiry}`;
  }

  function onSearch(): void {
    if (searchTimer !== null) {
      clearTimeout(searchTimer);
    }
    searchTimer = setTimeout(() => {
      searchTimer = null;
      void reportUserFailure(loadUsers(true));
    }, SEARCH_DELAY_MS);
  }

  function submitSearch(event: SubmitEvent): void {
    event.preventDefault();
    if (searchTimer !== null) {
      clearTimeout(searchTimer);
      searchTimer = null;
    }
    void reportUserFailure(loadUsers(true));
  }

  async function reportUserFailure(pending: Promise<string | null>): Promise<void> {
    const failure = await pending;
    if (failure !== null) {
      panelError = failure;
    }
  }

  function replaceUserRow(updated: AdminUser): void {
    users = users.map((entry) => (entry.user.id === updated.user.id ? updated : entry));
  }

  function setRowMessage(userId: Id, text: string, error: boolean): void {
    rowMessages = { ...rowMessages, [userId]: { text, error } };
  }

  function quotaValue(entry: AdminUser): string {
    return quotaDrafts[entry.user.id] ??
      (entry.storage_quota_bytes === null ? "" : String(entry.storage_quota_bytes));
  }

  function editQuota(userId: Id, event: Event): void {
    quotaDrafts = { ...quotaDrafts, [userId]: (event.currentTarget as HTMLInputElement).value };
  }

  function editPassword(userId: Id, event: Event): void {
    passwordDrafts = { ...passwordDrafts, [userId]: (event.currentTarget as HTMLInputElement).value };
  }

  async function patchUser(entry: AdminUser, patch: AdminUserPatch, done: string): Promise<boolean> {
    const userId = entry.user.id;
    if (userBusyId !== null) {
      return false;
    }
    userBusyId = userId;
    const outcome = await updateAdminUser(userId, patch);
    userBusyId = null;
    if (outcome.ok) {
      replaceUserRow(outcome.value);
      setRowMessage(userId, done, false);
      return true;
    }
    setRowMessage(userId, outcome.error, true);
    return false;
  }

  function toggleDisabled(entry: AdminUser): void {
    const disabling = !entry.is_disabled;
    void patchUser(
      entry,
      { is_disabled: disabling },
      disabling ? "Compte désactivé." : "Compte réactivé.",
    );
  }

  async function saveQuota(entry: AdminUser): Promise<void> {
    const userId = entry.user.id;
    const parsed = parseCount(quotaValue(entry), true);
    if (!parsed.ok) {
      setRowMessage(userId, "Le quota doit être un nombre entier d'octets, ou vide pour le quota par défaut.", true);
      return;
    }
    const saved = await patchUser(
      entry,
      { storage_quota_bytes: parsed.value },
      parsed.value === null ? "Quota par défaut rétabli." : `Quota fixé à ${formatBytes(parsed.value)}.`,
    );
    if (saved) {
      const drafts = { ...quotaDrafts };
      delete drafts[userId];
      quotaDrafts = drafts;
    }
  }

  async function revokeSessions(entry: AdminUser): Promise<void> {
    const userId = entry.user.id;
    if (userBusyId !== null) {
      return;
    }
    userBusyId = userId;
    const outcome = await revokeAdminUserSessions(userId);
    userBusyId = null;
    if (outcome.ok) {
      replaceUserRow({ ...entry, active_sessions: 0 });
      setRowMessage(userId, `${plural(outcome.value, "session")} fermée${outcome.value > 1 ? "s" : ""}.`, false);
    } else {
      setRowMessage(userId, outcome.error, true);
    }
  }

  async function resetPassword(entry: AdminUser): Promise<void> {
    const userId = entry.user.id;
    const password = passwordDrafts[userId] ?? "";
    const length = Array.from(password).length;
    if (length < PASSWORD_MIN || length > PASSWORD_MAX) {
      passwordResults = {
        ...passwordResults,
        [userId]: { text: `Le mot de passe doit contenir entre ${PASSWORD_MIN} et ${PASSWORD_MAX} caractères.`, error: true },
      };
      return;
    }
    if (userBusyId !== null) {
      return;
    }
    userBusyId = userId;
    const outcome = await resetAdminUserPassword(userId, password);
    userBusyId = null;
    if (outcome.ok) {
      const revoked = outcome.value;
      replaceUserRow({ ...entry, active_sessions: 0 });
      passwordResults = {
        ...passwordResults,
        [userId]: {
          text: `Mot de passe réinitialisé : ${plural(revoked, "session")} fermée${revoked > 1 ? "s" : ""}.`,
          error: false,
        },
      };
      const drafts = { ...passwordDrafts };
      delete drafts[userId];
      passwordDrafts = drafts;
    } else {
      passwordResults = { ...passwordResults, [userId]: { text: outcome.error, error: true } };
    }
  }

  function storageLabel(entry: AdminUser): string {
    const used = formatBytes(entry.storage_used_bytes);
    if (entry.storage_quota_bytes !== null) {
      return `${used} sur ${formatBytes(entry.storage_quota_bytes)}`;
    }
    const fallback = settings?.default_storage_quota_bytes ?? null;
    return fallback === null ? `${used} (quota par défaut : illimité)` : `${used} sur ${formatBytes(fallback)} (défaut)`;
  }

  async function resetTag(guildId: Id): Promise<void> {
    if (guildBusyId !== null) {
      return;
    }
    if (confirmingTag !== guildId) {
      confirmingTag = guildId;
      return;
    }
    guildBusyId = guildId;
    try {
      await request<unknown>("DELETE", `/admin/guilds/${idSegment(guildId)}/tag`);
      tagNotices = { ...tagNotices, [guildId]: "Tag réinitialisé et retiré des profils qui l'affichaient." };
    } catch (error) {
      guildErrors = {
        ...guildErrors,
        [guildId]: error instanceof ApiError && error.status === 404 ? "Ce serveur n'a pas de tag." : "Le tag n'a pas pu être réinitialisé.",
      };
    } finally {
      guildBusyId = null;
      confirmingTag = null;
    }
  }

  async function removeGuild(guildId: Id): Promise<void> {
    if (guildBusyId !== null) {
      return;
    }
    if (confirmingGuild !== guildId) {
      confirmingGuild = guildId;
      return;
    }
    guildBusyId = guildId;
    const outcome = await deleteAdminGuild(guildId);
    guildBusyId = null;
    confirmingGuild = null;
    if (outcome.ok) {
      guilds = guilds.filter((entry) => entry.guild.id !== guildId);
      const errors = { ...guildErrors };
      delete errors[guildId];
      guildErrors = errors;
      void refreshOverview();
    } else {
      guildErrors = { ...guildErrors, [guildId]: outcome.error };
    }
  }

  function chooseReportStatus(value: string): void {
    reportStatus = REPORT_STATUSES.find((status) => status === value) ?? null;
    void refreshReports();
  }

  function guildName(guildId: Id): string {
    return (
      guilds.find((entry) => entry.guild.id === guildId)?.guild.name ??
      $app.guilds.find((entry) => entry.id === guildId)?.name ??
      `Serveur ${guildId}`
    );
  }

  function userName(userId: Id | null): string {
    if (userId === null) {
      return "inconnu";
    }
    const listed = users.find((entry) => entry.user.id === userId)?.user ?? null;
    return displayName(listed, userId);
  }

  async function purge(): Promise<void> {
    if (maintenanceBusy) {
      return;
    }
    maintenanceBusy = true;
    maintenanceError = null;
    const outcome = await purgeInstance();
    maintenanceBusy = false;
    if (outcome.ok) {
      const report = outcome.value;
      maintenanceResult = `Purge terminée : ${plural(report.expired_sessions, "session expirée")}, ${plural(report.orphan_uploads, "envoi orphelin")} et ${plural(report.stray_files, "fichier égaré")} supprimés. Conservation : ${plural(report.expired_messages ?? 0, "message")}, ${plural(report.expired_attachments ?? 0, "fichier joint")} et ${plural(report.expired_audit_entries ?? 0, "entrée")} du journal d'audit au-delà de la durée fixée, supprimés définitivement. Aperçus de liens de plus de 7 jours retirés : ${String(report.expired_link_previews ?? 0)}.`;
      void refreshOverview();
    } else {
      maintenanceError = outcome.error;
    }
  }

  async function backup(): Promise<void> {
    if (maintenanceBusy) {
      return;
    }
    maintenanceBusy = true;
    maintenanceError = null;
    const outcome = await backupInstance();
    maintenanceBusy = false;
    if (outcome.ok) {
      const report = outcome.value;
      maintenanceResult = `Sauvegarde créée le ${formatDate(report.created_at)} dans ${report.directory} : base ${formatBytes(report.database_bytes)}, ${plural(report.files, "fichier")}, archive ${formatBytes(report.archive_bytes)}.`;
    } else {
      maintenanceError = outcome.error;
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer l'administration" onclick={onclose}
  ></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="admin-title"
    data-testid="admin-panel"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="server" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="admin-title">Administration de l'instance</h2>
        <p class="ui-dialog-subtitle">Comptes, serveurs, réglages, confidentialité et maintenance</p>
      </div>
      <button
        type="button"
        class="button-quiet ui-compact"
        data-testid="admin-refresh"
        title="Actualiser"
        disabled={refreshing}
        onclick={() => void refreshAll()}
      >
        <Icon name="refresh" size={14} />
        <span class="refresh-label">{refreshing ? "Actualisation…" : "Actualiser"}</span>
      </button>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>

    <div class="ui-dialog-body">
      {#if gated}
        <section class="gate" aria-labelledby="admin-gate-title" data-testid="admin-2fa-gate">
          <span class="gate-mark" aria-hidden="true"><Icon name="shield-check" size={32} /></span>
          <h3 id="admin-gate-title">Double authentification obligatoire</h3>
          <p>
            Le Panneau Admin donne accès à tous les comptes de l'instance. Activez d'abord la double authentification
            (TOTP) sur ce compte : le serveur refuse toute route d'administration sans elle.
          </p>
          <button type="button" class="button-primary" data-testid="admin-2fa-enable" onclick={onsecurity}>
            Activer la double authentification
          </button>
        </section>
      {:else}
      {#if panelError}
        <p class="ui-alert danger" role="alert" data-testid="admin-error">{panelError}</p>
      {/if}

      <section aria-labelledby="admin-overview-title">
        <h3 id="admin-overview-title">Vue d'ensemble</h3>
        {#if overview}
          <dl class="stats">
            <div>
              <dt>Comptes</dt>
              <dd data-testid="admin-stat-users">{String(overview.users)}</dd>
              <dd class="detail">
                {plural(overview.disabled_users, "désactivé")} · {plural(overview.deleted_users, "supprimé")}
                · {plural(overview.admins, "admin")} · {overview.online_users} en ligne
              </dd>
            </div>
            <div>
              <dt>Serveurs</dt>
              <dd data-testid="admin-stat-guilds">{String(overview.guilds)}</dd>
              <dd class="detail">
                {plural(overview.channels, "salon")} · {plural(overview.voice_sessions, "session vocale")}
              </dd>
            </div>
            <div>
              <dt>Messages</dt>
              <dd data-testid="admin-stat-messages">{String(overview.messages)}</dd>
              <dd class="detail">
                {plural(overview.attachments, "pièce jointe")} ({formatBytes(overview.attachment_bytes)})
              </dd>
            </div>
            <div>
              <dt>Disque</dt>
              <dd data-testid="admin-stat-disk">
                {formatBytes(overview.files_on_disk_bytes + overview.database_bytes)}
              </dd>
              <dd class="detail">
                fichiers {formatBytes(overview.files_on_disk_bytes)} · base {formatBytes(overview.database_bytes)}
              </dd>
            </div>
            <div>
              <dt>Mémoire</dt>
              <dd data-testid="admin-stat-memory">
                {overview.memory_rss_bytes === null ? "non disponible" : formatBytes(overview.memory_rss_bytes)}
              </dd>
              <dd class="detail">mémoire résidente du serveur</dd>
            </div>
            <div>
              <dt>En service depuis</dt>
              <dd>{formatDuration(overview.uptime_secs)}</dd>
              <dd class="detail">version {overview.version}</dd>
            </div>
            <div>
              <dt>Signalements ouverts</dt>
              <dd>{String(overview.open_reports)}</dd>
              <dd class="detail">inscriptions : {MODE_LABELS[overview.registration_mode]}</dd>
            </div>
          </dl>
        {:else}
          <p class="ui-hint">{refreshing ? "Chargement…" : "Vue d'ensemble indisponible."}</p>
        {/if}
      </section>

      <section aria-labelledby="admin-settings-title">
        <h3 id="admin-settings-title">Réglages</h3>
        {#if settings}
          <form class="grid" onsubmit={saveSettings}>
            <label class="ui-form-label">
              Inscriptions
              <RcordSelect
                testid="admin-registration-mode"
                bind:value={draftMode}
                options={MODES.map((mode) => ({ value: mode, label: MODE_LABELS[mode] }))}
              />
            </label>
            <label class="ui-form-label">
              Quota par défaut (octets, vide = illimité)
              <input class="ui-field" type="text" inputmode="numeric" bind:value={draftQuota} data-testid="admin-quota-default" />
            </label>
            <label class="ui-form-label">
              Quota de toute l'instance (octets, vide = illimité)
              <input
                class="ui-field"
                type="text"
                inputmode="numeric"
                bind:value={draftInstanceQuota}
                data-testid="admin-quota-instance"
              />
            </label>
            <label class="ui-form-label">
              Taille maximale d'un fichier (octets)
              <input
                class="ui-field"
                type="text"
                inputmode="numeric"
                bind:value={draftMaxFile}
                aria-describedby={hostCeiling === null ? undefined : "admin-max-file-ceiling"}
                data-testid="admin-max-file"
              />
              {#if hostCeiling !== null}
                <span class="ui-hint" id="admin-max-file-ceiling" data-testid="admin-max-file-ceiling">
                  Plafond fixé par l'hébergeur (RCORD_MAX_UPLOAD_MB) : {formatBytes(hostCeiling)}. Au-delà de 10 Mio, les fichiers partent par
                  morceaux et reprennent après une coupure.
                </span>
              {/if}
            </label>
            <label class="ui-form-label">
              Serveurs par utilisateur (vide = illimité)
              <input class="ui-field" type="text" inputmode="numeric" bind:value={draftMaxGuilds} data-testid="admin-max-guilds" />
            </label>
            <label class="ui-form-label">
              Conservation des envois non rattachés (heures)
              <input class="ui-field" type="text" inputmode="numeric" bind:value={draftRetention} data-testid="admin-upload-retention" />
            </label>
            <label class="ui-choice wide">
              <input type="checkbox" bind:checked={draftLinkPreviews} data-testid="admin-link-previews" />
              Aperçus de liens : le serveur va chercher le titre, la description et la miniature des
              liens publiés (https seulement, jamais vers une adresse privée)
            </label>
            <fieldset class="wide retention" data-testid="admin-retention">
              <legend>Durées de conservation</legend>
              <div class="retention-fields">
                {#each RETENTION_FIELDS as field (field.key)}
                  <div class="retention-field">
                    <label class="ui-form-label">
                      {field.label} (jours, vide = illimitée)
                      <input
                        class="ui-field"
                        type="text"
                        inputmode="numeric"
                        maxlength="4"
                        placeholder="Illimitée"
                        bind:value={retentionDrafts[field.key].days}
                        disabled={retentionDrafts[field.key].unlimited}
                        data-testid={field.testid}
                      />
                    </label>
                    <label class="check">
                      <input
                        type="checkbox"
                        aria-label={`${field.label} : illimitée`}
                        bind:checked={retentionDrafts[field.key].unlimited}
                        data-testid={`${field.testid}-unlimited`}
                      />
                      Illimitée
                    </label>
                  </div>
                {/each}
              </div>
              <p class="ui-alert warning" data-testid="admin-retention-warning">
                Attention : la purge supprime définitivement, pour tout le monde, les messages, les
                fichiers et les entrées du journal d'audit plus anciens que la durée choisie, y compris
                ceux qui existent déjà. Seule une sauvegarde antérieure permet de les retrouver.
              </p>
            </fieldset>
            <div class="actions wide">
              <button class="button-primary" type="submit" data-testid="admin-settings-save" disabled={settingsBusy}>
                {settingsBusy ? "Enregistrement…" : "Enregistrer les réglages"}
              </button>
              {#if settingsSaved}
                <span class="saved" role="status" data-testid="admin-settings-saved">{settingsSaved}</span>
              {/if}
            </div>
            {#if settingsError}
              <p class="error wide" role="alert" data-testid="admin-settings-error">{settingsError}</p>
            {/if}
          </form>
        {:else}
          <p class="ui-hint">{refreshing ? "Chargement…" : "Réglages indisponibles."}</p>
        {/if}
      </section>

      <section aria-labelledby="admin-privacy-title">
        <h3 id="admin-privacy-title">Page « Confidentialité &amp; Données »</h3>
        {#if privacy}
          <form class="privacy" onsubmit={savePrivacy}>
            <label class="ui-form-label">
              Texte affiché aux utilisateurs
              <textarea
                class="ui-field"
                rows="8"
                spellcheck="true"
                aria-describedby="admin-privacy-counter admin-privacy-hint"
                bind:value={privacyDraft}
                data-testid="admin-privacy-text"
              ></textarea>
            </label>
            <p
              class="hint counter"
              class:over={privacyOver}
              id="admin-privacy-counter"
              data-testid="admin-privacy-counter"
              data-count={privacyLength}
            >
              {privacyLength.toLocaleString("fr-FR")} / {POLICY_LIMIT} caractères
            </p>
            <p class="ui-hint" id="admin-privacy-hint">
              Texte brut, affiché tel quel dans la fenêtre « Confidentialité &amp; Données » de l'écran
              de connexion et des paramètres utilisateur : aucune mise en forme, aucun HTML. Laissez vide pour
              afficher le texte par défaut.
              {privacy.updated_at === null
                ? "Jamais modifié."
                : `Dernière modification : ${formatDate(privacy.updated_at)}.`}
            </p>
            {#if privacyOver}
              <p class="ui-alert danger" role="alert" data-testid="admin-privacy-over">
                Le texte dépasse la limite de {POLICY_LIMIT} caractères : raccourcissez-le pour
                l'enregistrer.
              </p>
            {/if}
            <div class="ui-actions">
              <button class="button-primary" type="submit" data-testid="admin-privacy-save" disabled={privacyBusy || privacyOver}>
                {privacyBusy ? "Enregistrement…" : "Enregistrer"}
              </button>
              {#if privacySaved}
                <span class="saved" role="status" data-testid="admin-privacy-saved">{privacySaved}</span>
              {/if}
            </div>
            {#if privacyError}
              <p class="ui-alert danger" role="alert" data-testid="admin-privacy-error">{privacyError}</p>
            {/if}
          </form>
        {:else if privacyLoadError}
          <p class="ui-alert danger" role="alert" data-testid="admin-privacy-load-error">{privacyLoadError}</p>
        {:else}
          <p class="ui-hint">{refreshing ? "Chargement…" : "Texte de confidentialité indisponible."}</p>
        {/if}
      </section>

      <section aria-labelledby="admin-announcements-title">
        <h3 id="admin-announcements-title">Annonces officielles rcord</h3>
        {#await import("./admin/SystemAnnouncements.svelte") then loaded}
          <loaded.default />
        {:catch}
          <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Annonces indisponible hors ligne : reconnectez-vous puis réessayez.</p>
        {/await}
      </section>

      <section aria-labelledby="admin-instance-ai-title">
        <h3 id="admin-instance-ai-title">IA locale de l'instance</h3>
        {#await import("./admin/InstanceAiSettings.svelte")}
          <p class="ui-hint" role="status">Chargement… Tout ce que lit l'IA part vers le moteur réglé ici, qui peut être un service extérieur.</p>
        {:then loaded}
          <loaded.default />
        {:catch}
          <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Réglages de l'IA locale indisponible hors ligne : reconnectez-vous puis réessayez.</p>
        {/await}
      </section>

      <section aria-labelledby="admin-activity-title">
        <h3 id="admin-activity-title">Applications embarquées (activités)</h3>
        {#await import("./admin/ActivityAppsReview.svelte") then loaded}
          <loaded.default />
        {:catch}
          <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Applications embarquées indisponible hors ligne : reconnectez-vous puis réessayez.</p>
        {/await}
      </section>

      <section aria-labelledby="admin-marketplace-title">
        <h3 id="admin-marketplace-title">Marketplace des mods</h3>
        {#await import("./admin/MarketplaceReview.svelte") then loaded}
          <loaded.default />
        {:catch}
          <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Modération du Marketplace indisponible hors ligne : reconnectez-vous puis réessayez.</p>
        {/await}
      </section>

      <section aria-labelledby="admin-decorations-title">
        <h3 id="admin-decorations-title">Décorations d'avatar importées</h3>
        {#await import("./admin/CustomDecorations.svelte") then loaded}
          <loaded.default />
        {:catch}
          <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Décorations importées indisponibles hors ligne : reconnectez-vous puis réessayez.</p>
        {/await}
      </section>

      <section aria-labelledby="admin-health-title">
        <h3 id="admin-health-title">Rapport de santé hebdomadaire</h3>
        {#await import("./admin/HealthReportSettings.svelte") then loaded}
          <loaded.default />
        {:catch}
          <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Rapport de santé indisponible hors ligne : reconnectez-vous puis réessayez.</p>
        {/await}
      </section>

      <section aria-labelledby="admin-invites-title">
        <h3 id="admin-invites-title">Invitations d'inscription</h3>
        <form class="inline" onsubmit={createInvite}>
          <label class="ui-form-label">
            Utilisations maximales (vide = illimitées)
            <input class="ui-field" type="text" inputmode="numeric" bind:value={inviteUses} data-testid="admin-invite-uses" />
          </label>
          <label class="ui-form-label">
            Expiration
            <RcordSelect
              testid="admin-invite-ttl"
              bind:value={inviteTtl}
              options={INVITE_LIFETIMES.map((lifetime) => ({ value: lifetime.seconds, label: lifetime.label }))}
            />
          </label>
          <button class="button-primary" type="submit" data-testid="admin-invite-create" disabled={inviteBusy}>
            Créer une invitation
          </button>
        </form>
        {#if createdCode}
          <p class="ui-alert success" role="status">Nouveau code : <code data-rcord-sensitive="invite">{createdCode}</code></p>
        {/if}
        {#if inviteError}
          <p class="ui-alert danger" role="alert">{inviteError}</p>
        {/if}
        <ul class="rows">
          {#each invites as invite (invite.code)}
            <li data-testid={`admin-invite-${invite.code}`}>
              <span class="text">
                <code data-rcord-sensitive="invite">{invite.code}</code>
                <small>
                  {inviteUsage(invite)} · créée le {formatDate(invite.created_at)}{invite.created_by === null
                    ? ""
                    : ` par ${userName(invite.created_by)}`}
                </small>
              </span>
              <button
                type="button"
                class="button-danger"
                data-testid={`admin-invite-revoke-${invite.code}`}
                disabled={inviteBusy}
                onclick={() => void revokeInvite(invite.code)}
              >
                Révoquer
              </button>
            </li>
          {:else}
            <li class="empty">Aucune invitation active.</li>
          {/each}
        </ul>
      </section>

      <section aria-labelledby="admin-users-title" data-rcord-protected="admin-accounts">
        <h3 id="admin-users-title">Comptes</h3>
        <form class="inline" role="search" aria-label="Rechercher un compte" onsubmit={submitSearch}>
          <label class="ui-form-label">
            Rechercher un compte
            <input
              class="ui-field"
              type="search"
              bind:value={userQuery}
              oninput={onSearch}
              placeholder="Nom d'utilisateur ou nom affiché"
              data-testid="admin-user-search"
            />
          </label>
          <button class="button-primary" type="submit" disabled={usersLoading}>Rechercher</button>
        </form>
        <ul class="rows">
          {#each users as entry (entry.user.id)}
            {@const userId = entry.user.id}
            {@const message = rowMessages[userId]}
            {@const passwordResult = passwordResults[userId]}
            <li
              class="user"
              data-testid={`admin-user-${userId}`}
              data-disabled={entry.is_disabled}
              data-admin={entry.is_instance_admin}
            >
              <span class="text">
                <span class="name-line">
                  <strong>{displayName(entry.user)}</strong>
                  <small>@{entry.user.username}</small>
                  {#if userId === selfId}
                    <span class="badge">vous</span>
                  {/if}
                  {#if entry.is_instance_admin}
                    <span class="badge admin">admin</span>
                  {/if}
                  {#if entry.is_disabled}
                    <span class="badge off">désactivé</span>
                  {/if}
                  {#if entry.deleted}
                    <span class="badge off">supprimé</span>
                  {/if}
                </span>
                <small>
                  Créé le {formatDate(entry.created_at)} · {plural(entry.guilds_owned, "serveur possédé")}
                  · {plural(entry.active_sessions, "session active")} · stockage {storageLabel(entry)}
                </small>
              </span>
              {#if !entry.deleted}
                <span class="row-actions">
                  <button
                    type="button"
                    class={entry.is_disabled ? "button-primary ui-compact" : "button-danger ui-compact"}
                    data-testid={`admin-user-toggle-${userId}`}
                    disabled={userBusyId !== null}
                    onclick={() => toggleDisabled(entry)}
                  >
                    {entry.is_disabled ? "Réactiver" : "Désactiver"}
                  </button>
                  <button
                    type="button"
                    class="button-quiet"
                    data-testid={`admin-user-revoke-${userId}`}
                    disabled={userBusyId !== null}
                    onclick={() => void revokeSessions(entry)}
                  >
                    Fermer les sessions
                  </button>
                </span>
                <span class="row-fields">
                  <label class="ui-form-label">
                    Quota (octets, vide = défaut)
                    <input
                      class="ui-field"
                      type="text"
                      inputmode="numeric"
                      value={quotaValue(entry)}
                      oninput={(event) => editQuota(userId, event)}
                      data-testid={`admin-user-quota-${userId}`}
                    />
                  </label>
                  <button
                    class="button-quiet ui-compact"
                    type="button"
                    data-testid={`admin-user-quota-save-${userId}`}
                    disabled={userBusyId !== null}
                    onclick={() => void saveQuota(entry)}
                  >
                    Enregistrer le quota
                  </button>
                  <label class="ui-form-label">
                    Nouveau mot de passe
                    <input
                      class="ui-field"
                      type="password"
                      autocomplete="new-password"
                      maxlength={PASSWORD_MAX}
                      value={passwordDrafts[userId] ?? ""}
                      oninput={(event) => editPassword(userId, event)}
                      data-testid={`admin-user-password-${userId}`}
                    />
                  </label>
                  <button
                    class="button-quiet ui-compact"
                    type="button"
                    data-testid={`admin-user-password-save-${userId}`}
                    disabled={userBusyId !== null}
                    onclick={() => void resetPassword(entry)}
                  >
                    Réinitialiser le mot de passe
                  </button>
                </span>
              {/if}
              {#if message}
                <small
                  class={message.error ? "error" : "saved"}
                  role={message.error ? "alert" : "status"}
                  data-testid={`admin-user-result-${userId}`}
                >
                  {message.text}
                </small>
              {/if}
              {#if passwordResult}
                <small
                  class={passwordResult.error ? "error" : "saved"}
                  role={passwordResult.error ? "alert" : "status"}
                  data-testid={`admin-user-password-result-${userId}`}
                >
                  {passwordResult.text}
                </small>
              {/if}
            </li>
          {:else}
            <li class="empty">{usersLoading ? "Chargement des comptes…" : "Aucun compte trouvé."}</li>
          {/each}
        </ul>
        {#if !usersComplete}
          <button
            type="button"
            class="button-quiet more"
            data-testid="admin-user-more"
            disabled={usersLoading}
            onclick={() => void reportUserFailure(loadUsers(false))}
          >
            {usersLoading ? "Chargement…" : "Afficher plus de comptes"}
          </button>
        {/if}
      </section>

      <section aria-labelledby="admin-guilds-title">
        <h3 id="admin-guilds-title">Serveurs</h3>
        <ul class="rows">
          {#each guilds as entry (entry.guild.id)}
            {@const guildId = entry.guild.id}
            <li data-testid={`admin-guild-${guildId}`}>
              <span class="text">
                <strong>{entry.guild.name}</strong>
                <small>
                  propriétaire {entry.owner === null ? "inconnu" : `${displayName(entry.owner)} (@${entry.owner.username})`}
                  · {plural(entry.members, "membre")} · {plural(entry.channels, "salon")}
                  · {plural(entry.messages, "message")}
                </small>
                {#if guildErrors[guildId]}
                  <small class="error" role="alert">{guildErrors[guildId]}</small>
                {/if}
                {#if tagNotices[guildId]}
                  <small role="status" data-testid={`admin-guild-tag-reset-done-${guildId}`}>{tagNotices[guildId]}</small>
                {/if}
              </span>
              <span class="row-actions">
                {#if confirmingGuild === guildId}
                  <span class="warning">Supprimer définitivement ce serveur ?</span>
                  <button
                    type="button"
                    class="button-danger"
                    data-testid={`admin-guild-confirm-${guildId}`}
                    disabled={guildBusyId !== null}
                    onclick={() => void removeGuild(guildId)}
                  >
                    {guildBusyId === guildId ? "Suppression…" : "Confirmer la suppression"}
                  </button>
                  <button
                    type="button"
                    class="button-quiet"
                    disabled={guildBusyId !== null}
                    onclick={() => (confirmingGuild = null)}
                  >
                    Annuler
                  </button>
                {:else}
                  <button
                    type="button"
                    class="button-secondary"
                    data-testid={`admin-guild-tag-reset-${guildId}`}
                    disabled={guildBusyId !== null}
                    onclick={() => void resetTag(guildId)}
                  >
                    {confirmingTag === guildId ? "Confirmer la réinitialisation" : "Réinitialiser le tag"}
                  </button>
                  <button
                    type="button"
                    class="button-danger"
                    data-testid={`admin-guild-delete-${guildId}`}
                    disabled={guildBusyId !== null}
                    onclick={() => void removeGuild(guildId)}
                  >
                    Supprimer
                  </button>
                {/if}
              </span>
            </li>
          {:else}
            <li class="empty">Aucun serveur.</li>
          {/each}
        </ul>
      </section>

      <section aria-labelledby="admin-reports-title">
        <h3 id="admin-reports-title">Signalements de l'instance</h3>
        <label class="ui-form-label filter">
          Statut
          <RcordSelect
            testid="admin-report-filter"
            value={(reportStatus ?? "") as string}
            options={[
              ...REPORT_STATUSES.map((status) => ({ value: status as string, label: STATUS_LABELS[status] })),
              { value: "", label: "Tous" },
            ]}
            onchange={chooseReportStatus}
          />
        </label>
        {#if reportsError}
          <p class="ui-alert danger" role="alert">{reportsError}</p>
        {/if}
        <ul class="rows">
          {#each reports as report (report.id)}
            <li class="report" data-testid={`admin-report-${report.id}`} data-status={report.status}>
              <span class="text">
                <strong>
                  {guildName(report.guild_id)} · {report.target_message_id === null ? "membre" : "message"}
                  signalé : {userName(report.target_user_id)}
                </strong>
                <small>
                  par {userName(report.reporter_id)} le {formatDate(report.created_at)} ·
                  {STATUS_LABELS[report.status]}
                </small>
                {#if report.message_content}
                  <SpoilerQuote content={report.message_content} veiled={report.message_spoiler === true} testid="admin-report-excerpt" />
                {/if}
                <span class="reason">Raison : {report.reason}</span>
              </span>
            </li>
          {:else}
            <li class="empty">Aucun signalement.</li>
          {/each}
        </ul>
      </section>

      <section aria-labelledby="admin-maintenance-title">
        <h3 id="admin-maintenance-title">Maintenance</h3>
        <div class="ui-actions">
          <button
            type="button"
            class="button-quiet"
            data-testid="admin-purge"
            disabled={maintenanceBusy}
            onclick={() => void purge()}
          >
            Purger les données expirées
          </button>
          <button
            class="button-quiet ui-compact"
            type="button"
            data-testid="admin-backup"
            disabled={maintenanceBusy}
            onclick={() => void backup()}
          >
            Créer une sauvegarde
          </button>
        </div>
        {#if maintenanceBusy}
          <p class="ui-hint" role="status">Opération en cours…</p>
        {/if}
        {#if maintenanceResult}
          <p class="ui-alert success" role="status" data-testid="admin-maintenance-result">{maintenanceResult}</p>
        {/if}
        {#if maintenanceError}
          <p class="ui-alert danger" role="alert" data-testid="admin-maintenance-error">{maintenanceError}</p>
        {/if}
      </section>

      <section aria-labelledby="admin-security-title">
        <h3 id="admin-security-title">Journal de sécurité</h3>
        <p class="ui-hint">
          Actions d'administration réussies et refus 401 ou 403 sur les routes d'administration. Les droits
          d'administration ne se donnent que sur l'hôte : <code>rcord-cli admin promote &lt;nom&gt;</code>.
        </p>
        {#if securityLog.length === 0}
          <p class="ui-hint">Aucune entrée pour l'instant.</p>
        {:else}
          <ul class="security-log" data-testid="admin-security-log">
            {#each securityLog as entry (entry.id)}
              <li class:denied={entry.outcome === "denied"}>
                <span class="outcome">{OUTCOME_LABELS[entry.outcome]} {entry.status}</span>
                <span class="route">{entry.method} {entry.route}</span>
                <span class="meta">{formatDate(entry.created_at)} · {entry.ip_addr ?? "adresse inconnue"}{entry.user_id ? ` · compte ${entry.user_id}` : ""}</span>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
      {/if}
    </div>
  </div>
</div>

<style>
  .gate {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    max-width: 460px;
    margin: 24px auto;
    text-align: center;
  }
  .gate-mark {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 64px;
    height: 64px;
    border-radius: 50%;
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .gate p {
    margin: 0;
    color: var(--text-muted);
    line-height: 1.4;
  }
  .security-log {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .security-log li {
    display: grid;
    grid-template-columns: 7rem minmax(0, 1fr);
    gap: 2px 10px;
    padding: 6px 8px;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    font-size: 0.8125rem;
  }
  .security-log li.denied .outcome {
    color: var(--text-danger, var(--danger));
  }
  .security-log .outcome {
    font-weight: 700;
  }
  .security-log .route {
    overflow-wrap: anywhere;
    font-family: var(--font-code, monospace);
  }
  .security-log .meta {
    grid-column: 2;
    color: var(--text-faint);
  }
  .panel {
    width: min(980px, 100%);
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
    gap: 8px;
    margin: 0;
  }
  dt {
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  dd.detail {
    color: var(--text-faint);
    font-size: 0.75rem;
    font-weight: 400;
    overflow-wrap: anywhere;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 10px;
  }
  .wide {
    grid-column: 1 / -1;
  }
  form.inline {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 8px;
    margin-bottom: 10px;
  }
  label.filter {
    max-width: 240px;
    margin-bottom: 10px;
  }
  fieldset.retention {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    margin: 0;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
  }
  fieldset.retention legend {
    padding: 0 6px;
    color: var(--text-muted);
    font-size: 0.75rem;
    text-transform: uppercase;
  }
  .retention-fields {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 10px;
  }
  .retention-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  label.check {
    display: flex;
    font-size: 0.8125rem;
    flex: none;
    flex-direction: row;
    align-items: center;
    gap: 6px;
    min-width: 0;
    color: var(--text-normal);
    cursor: pointer;
  }
  label.check input {
    margin: 0;
    padding: 0;
    accent-color: var(--accent);
  }
  .retention-field input:disabled {
    opacity: 0.6;
  }
  form.privacy {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .counter {
    font-variant-numeric: tabular-nums;
  }
  .counter.over {
    color: var(--text-danger);
  }
  fieldset.retention .warning {
    margin: 0;
  }
  .more {
    margin-top: 8px;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .rows li.user,
  .rows li.report {
    flex-direction: column;
    align-items: stretch;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .name-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .row-actions,
  .row-fields {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 6px;
  }
  small {
    color: var(--text-faint);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .report :global(blockquote) {
    margin: 2px 0;
    padding: 4px 8px;
    border-left: 3px solid var(--border-strong);
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .reason {
    overflow-wrap: anywhere;
  }
  code {
    word-break: break-all;
  }
  .panel {
    height: min(860px, 100%);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px 16px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-raised);
  }
  h3 {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .stats div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 12px 14px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  dd {
    margin: 0;
    color: var(--text-strong);
    font-size: 1.375rem;
    font-weight: 700;
    letter-spacing: -0.01em;
    font-variant-numeric: tabular-nums;
  }
  form.inline > label,
  .row-fields > label {
    flex: 1 1 160px;
  }
  textarea {
    min-height: 120px;
    font: inherit;
    font-size: 0.875rem;
    resize: vertical;
  }
  .rows li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 10px;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    font-size: 0.8125rem;
    transition: border-color var(--transition);
  }
  .rows li:hover {
    border-color: var(--border-strong);
  }
  .rows li.empty {
    justify-content: center;
    border-color: transparent;
    background-color: transparent;
    color: var(--text-faint);
  }
  .name-line strong {
    color: var(--text-strong);
  }
  .badge {
    padding: 1px 8px;
    border-radius: var(--radius-pill);
    background-color: var(--bg-selected);
    color: var(--text-normal);
    font-size: 0.6875rem;
    font-weight: 700;
  }
  .badge.admin {
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .badge.off {
    background-color: var(--bg-danger-soft);
    color: var(--text-danger);
  }
  .error {
    color: var(--text-danger);
  }
  .saved {
    color: var(--text-success);
  }
  .warning {
    color: var(--text-warning);
  }
  @media (max-width: 767px) {
    .panel {
      height: 100%;
    }
    section {
      padding: 12px;
    }
    .panel .ui-dialog-mark {
      display: none;
    }
    .panel .ui-dialog-title,
    .panel .ui-dialog-subtitle {
      overflow: visible;
      text-overflow: clip;
      white-space: normal;
      overflow-wrap: anywhere;
    }
    .refresh-label {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .hint {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
</style>
