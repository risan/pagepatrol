import type { Component } from 'vue';
import {
  BookOpenCheckIcon,
  FilesIcon,
  GaugeIcon,
  LayoutDashboardIcon,
  UsersRoundIcon,
  WaypointsIcon,
} from '@lucide/vue';
import type { RouteParams } from 'vue-router';

export type TrafficView = 'overview' | 'pages' | 'engagement' | 'sources' | 'visitors' | 'speed';

/** The pages of the traffic report. They share one report, and only Speed asks the server for more. */
export const trafficViews: { key: TrafficView; label: string; icon: Component }[] = [
  { key: 'overview', label: 'Overview', icon: LayoutDashboardIcon },
  { key: 'pages', label: 'Pages', icon: FilesIcon },
  { key: 'engagement', label: 'Engagement', icon: BookOpenCheckIcon },
  { key: 'sources', label: 'Sources', icon: WaypointsIcon },
  { key: 'visitors', label: 'Visitors', icon: UsersRoundIcon },
  { key: 'speed', label: 'Speed', icon: GaugeIcon },
];

/** The overview has the plain address of the dashboard. */
export function viewParams(key: TrafficView): { view: string | null } {
  return { view: key === 'overview' ? null : key };
}

export function viewOf(params: RouteParams): (typeof trafficViews)[number] {
  // The router takes capitals in an address too.
  const view = String(params.view).toLowerCase();

  return trafficViews.find(({ key }) => key === view) ?? trafficViews[0];
}
