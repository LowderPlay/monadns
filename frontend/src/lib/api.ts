import { auth } from "./auth_state.svelte";

export type ResolverProtocol = "Plain" | "Tls" | "Https";
export type FailoverMode = "global" | "disabled" | "custom";

export interface CustomNameserverConfig {
	addr: string;
	protocol: ResolverProtocol;
	tls_dns_name: string | null;
}

export type UpstreamResolverConfig =
	| { type: "Quad9Https" }
	| { type: "CloudflareHttps" }
	| { type: "GoogleHttps" }
	| { type: "Custom"; nameservers: CustomNameserverConfig[] };

export interface InterfaceConfig {
	name: string;
	fwmark: number;
	table_id: number;
	tcp_mss_clamp: number | null;
	ipv4_snat: string | null;
	ipv6_snat: string | null;
	health_check_enabled: boolean;
	health_check_any_host: boolean;
	health_check_hosts: string[];
	health_check_latency_threshold_ms: number;
	health_check_packet_loss_threshold_percent: number;
	failover_mode: FailoverMode;
	failover_interfaces: string[];
}

export type DnsRoutingMode = "system" | "default_interface" | "follow_policy" | "follow_policy_or_system";

export interface Config {
	interfaces: InterfaceConfig[];
	default_interface: string;
	ipv4_subnet: string;
	ipv6_subnet: string;
	dns_routing_mode: DnsRoutingMode;
	upstream_resolver: UpstreamResolverConfig;
	export_enabled: boolean;
	health_check_interval_seconds: number;
	health_check_timeout_seconds: number;
	health_check_ping_count: number;
	failover_recovery_delay_seconds: number;
	failover_interfaces: string[];
}

export interface PatchConfig {
	interfaces?: InterfaceConfig[];
	default_interface?: string;
	ipv4_subnet?: string;
	ipv6_subnet?: string;
	dns_routing_mode?: DnsRoutingMode;
	upstream_resolver?: UpstreamResolverConfig;
	export_enabled?: boolean;
	health_check_interval_seconds?: number;
	health_check_timeout_seconds?: number;
	health_check_ping_count?: number;
	failover_recovery_delay_seconds?: number;
	failover_interfaces?: string[];
}

export interface DomainRule {
	enabled?: boolean;
	id?: number;
	domain: string;
	include_subdomains: boolean;
	interface: string | null;
}

export interface DomainList {
	id?: number;
	url: string;
	update_interval_seconds: number;
	include_subdomains: boolean;
	last_updated: string | null;
	interface: string | null;
	priority: number;
}

export interface IpRule {
	enabled?: boolean;
	id?: number;
	subnet: string;
	interface: string | null;
}

export interface IpList {
	id?: number;
	url: string;
	update_interval_seconds: number;
	last_updated: string | null;
	interface: string | null;
	priority: number;
}

export interface GeoSource {
	id?: number;
	url: string;
	type: "geosite" | "geoip";
	update_interval_seconds: number;
	last_updated: string | null;
}

export interface AvailableGeoOptions {
	geosite: string[];
	geoip: string[];
}

export interface InterfaceHealthStatus {
	interface: string;
	host: string;
	enabled: boolean;
	healthy: boolean;
	latency_ms: number | null;
	packet_loss_percent: number;
	healthy_since_ms: number | null;
	last_unhealthy_at_ms: number | null;
	updated_at_ms: number | null;
	error: string | null;
}

async function request<T>(path: string, options: RequestInit = {}): Promise<T> {
	const headers = new Headers(options.headers);
	if (auth.key) {
		headers.set("X-Api-Key", auth.key);
	}
	if (options.body && typeof options.body === "string") {
		headers.set("Content-Type", "application/json");
	}

	const response = await fetch(path, { ...options, headers });

	if (response.status === 401 || response.status === 403) {
		auth.needsLogin = true;
		throw new Error("Unauthorized");
	}

	if (!response.ok) {
		const error = response.headers.get("content-type")?.includes("application/json")
			? (await response.json()).error
			: await response.text();
		throw new Error(error || response.statusText);
	}

	const contentType = response.headers.get("Content-Type");
	if (contentType && contentType.includes("application/json")) {
		return response.json();
	}
	return response.text() as unknown as T;
}

function resource<T, Id extends string | number>(path: string) {
	return {
		all: () => request<T[]>(path),
		save: (item: T) => request<string>(path, { method: "POST", body: JSON.stringify(item) }),
		remove: (id: Id) => request<string>(`${path}/${encodeURIComponent(id)}`, { method: "DELETE" }),
	};
}

function source<T>(path: string) {
	return {
		...resource<T, number>(path),
		sync: (id: number) => request<string>(`${path}/${id}/sync`, { method: "POST" }),
	};
}

function orderedList<T>(path: string) {
	return {
		...source<T>(path),
		reorder: (ids: number[]) =>
			request<string>(`${path}/reorder`, { method: "POST", body: JSON.stringify(ids) }),
	};
}

export interface Sample {
	queries: number;
	intercepted: number;
	failures: number;
}
export interface DashboardData {
	traffic: {
		totals: Sample;
		average_ms: number | null;
		uptime_seconds: number;
		bucket_seconds: number;
		history: Sample[];
	};
	policies: {
		domain_rules: number;
		ip_rules: number;
		domain_lists: number;
		ip_lists: number;
		active_leases: number;
	};
	default_interface: string;
	effective_interface: string;
	default_dns_egress: string;
	interfaces: {
		name: string;
		enabled: boolean;
		any_host: boolean;
		hosts: string[];
		probes: InterfaceHealthStatus[];
	}[];
}

export interface Decision {
	policy: string;
	pattern: string;
	source: string | null;
	configured: string;
	preferred: string;
	effective: string;
	dns_egress: string | null;
	fwmark: number;
	table_id: number;
}

export const api = {
	version: () => request<string>("/api/version"),
	dashboard: () => request<DashboardData>("/api/dashboard"),
	testRule: (value: string) =>
		request<Decision | null>("/api/rules/test", { method: "POST", body: JSON.stringify({ value }) }),
	getConfig: () => request<Config>("/api/config"),
	patchConfig: (patch: PatchConfig) =>
		request<string>("/api/config", {
			method: "PATCH",
			body: JSON.stringify(patch),
		}),
	getInterfaceHealth: () => request<InterfaceHealthStatus[]>("/api/health/interfaces"),

	domains: resource<DomainRule, string>("/api/domains"),
	ips: resource<IpRule, string>("/api/ips"),
	domainLists: orderedList<DomainList>("/api/lists"),
	ipLists: orderedList<IpList>("/api/ip-lists"),
	geoSources: source<GeoSource>("/api/geo-sources"),
	getGeoOptions: () => request<AvailableGeoOptions>("/api/geo-options"),
};
