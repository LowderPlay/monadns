import type { InterfaceHealthStatus } from "./api";

export function interfaceState(
	enabled: boolean,
	anyHost: boolean,
	hostCount: number,
	results: InterfaceHealthStatus[],
	unavailable = false,
) {
	if (!enabled) return "Off";
	if (unavailable) return "Unavailable";
	if (!results.length) return "Pending";
	const ok = anyHost
		? results.some((s) => s.healthy)
		: results.length === hostCount && results.every((s) => s.healthy);
	return ok ? "Healthy" : "Unhealthy";
}
