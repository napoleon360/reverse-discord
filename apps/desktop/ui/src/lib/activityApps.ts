import { idSegment, request } from "./api";
import type { Id, User } from "./api";
import type { Application, ApplicationActivity } from "./appTypes";

export const ACTIVITY_DESCRIPTION_MAX = 200;
export const ACTIVITY_ENTRY_URL_MAX = 512;
export const ACTIVITY_SEATS_MAX = 25;

export type ActivityAppPatch = {
  entry_url?: string | null;
  description?: string;
  max_players?: number;
  enabled?: boolean;
};

export type ReviewableApp = {
  application_id: Id;
  name: string;
  owner: User;
  icon_url?: string | null;
  activity: ApplicationActivity;
};

export type ReviewableApps = { applications: ReviewableApp[]; frame_origins: string[] };

export function configureActivity(applicationId: Id, patch: ActivityAppPatch): Promise<Application> {
  return request<Application>("PATCH", `/applications/${idSegment(applicationId)}/activity`, patch);
}

function shaped(listing: Partial<ReviewableApps>): ReviewableApps {
  return {
    applications: Array.isArray(listing.applications) ? listing.applications : [],
    frame_origins: Array.isArray(listing.frame_origins) ? listing.frame_origins : [],
  };
}

export async function reviewableActivities(): Promise<ReviewableApps> {
  return shaped(await request<Partial<ReviewableApps>>("GET", "/admin/activity-apps"));
}

export async function reviewActivity(applicationId: Id, approved: boolean): Promise<ReviewableApps> {
  return shaped(
    await request<Partial<ReviewableApps>>("PUT", `/admin/activity-apps/${idSegment(applicationId)}`, { approved }),
  );
}
