<script lang="ts">
	import Dashboard from "./lib/Dashboard.svelte";
	import RuleTester from "./lib/RuleTester.svelte";
	import LayoutDashboard from "@lucide/svelte/icons/layout-dashboard";
	import ScanSearch from "@lucide/svelte/icons/scan-search";
	import Settings2 from "@lucide/svelte/icons/settings-2";
	import Globe from "@lucide/svelte/icons/globe";
	import Network from "@lucide/svelte/icons/network";
	import ListTree from "@lucide/svelte/icons/list-tree";
	import ListFilter from "@lucide/svelte/icons/list-filter";
	import Database from "@lucide/svelte/icons/database";
	import PanelLeft from "@lucide/svelte/icons/panel-left";
	import Sun from "@lucide/svelte/icons/sun";
	import Moon from "@lucide/svelte/icons/moon";
	import LogOut from "@lucide/svelte/icons/log-out";
	import BookOpen from "@lucide/svelte/icons/book-open";
	import { Tooltip } from "bits-ui";
	import SidebarLink from "./lib/SidebarLink.svelte";
	import ChevronRight from "@lucide/svelte/icons/chevron-right";
	import Icon from "./assets/Icon.svelte";
	import { api } from "./lib/api";
	import { auth } from "./lib/auth_state.svelte";
	import ConfigTab from "./lib/ConfigTab.svelte";
	import DomainListsTab from "./lib/DomainListsTab.svelte";
	import DomainsTab from "./lib/DomainsTab.svelte";
	import GeoSourcesTab from "./lib/GeoSourcesTab.svelte";
	import IpListsTab from "./lib/IpListsTab.svelte";
	import IpRulesTab from "./lib/IpRulesTab.svelte";
	import LoginOverlay from "./lib/LoginOverlay.svelte";
	import Toast from "./lib/Toast.svelte";
	import { Button } from "$lib/components/ui/button";
	import * as Dialog from "$lib/components/ui/dialog";

	const version = api.version().catch(() => null);
	const groups = [
		{
			name: "Resolver",
			links: [
				{ path: "dashboard", label: "Dashboard", icon: LayoutDashboard, page: Dashboard },
				{ path: "settings", label: "Settings", icon: Settings2, page: ConfigTab },
			],
		},
		{
			name: "Routing rules",
			links: [
				{ path: "domain-rules", label: "Domain rules", icon: Globe, page: DomainsTab },
				{ path: "ip-rules", label: "IP rules", icon: Network, page: IpRulesTab },
				{ path: "rule-tester", label: "Rule tester", icon: ScanSearch, page: RuleTester },
			],
		},
		{
			name: "Data sources",
			links: [
				{ path: "domain-lists", label: "Domain lists", icon: ListTree, page: DomainListsTab },
				{ path: "ip-lists", label: "IP lists", icon: ListFilter, page: IpListsTab },
				{ path: "geo-sources", label: "Geo sources", icon: Database, page: GeoSourcesTab },
			],
		},
	] as const;
	type Link = (typeof groups)[number]["links"][number];
	const links = groups.flatMap<Link>((group) => group.links);
	const settingsTabs = ["general", "interfaces", "failover"];

	function readRoute(hash = location.hash) {
		const [path, tab] = hash.slice(1).split("/");
		const link = links.find((item) => item.path === path) ?? links[0];
		return { link, tab: settingsTabs.includes(tab) ? tab : "general" };
	}

	let route = $state.raw(readRoute());
	let active = $derived(route.link);
	// Track the distance to the previous entry so cancelling Back also preserves Forward.
	let position: number = history.state?.monadnsPosition ?? 0;
	history.replaceState({ ...history.state, monadnsPosition: position }, "");
	let drawer = $state(false);
	let collapsed = $state(false);
	let dark = $state(localStorage.getItem("monadns-theme") !== "light");
	let dirty = $state(false);

	$effect(() => {
		document.documentElement.classList.toggle("dark", dark);
		localStorage.setItem("monadns-theme", dark ? "dark" : "light");
	});

	function canLeave(next: ReturnType<typeof readRoute>) {
		return next.link === active || !dirty || confirm("Discard unsaved settings?");
	}

	function showRoute(next: ReturnType<typeof readRoute>) {
		if (next.link !== active) dirty = false;
		route = next;
		drawer = false;
		window.scrollTo(0, 0);
	}

	function navigate(path: string) {
		const hash = "#" + path;
		const next = readRoute(hash);
		if (next.link === active && next.tab === route.tab) {
			drawer = false;
			return;
		}
		if (!canLeave(next)) return;
		history.pushState({ monadnsPosition: ++position }, "", hash);
		showRoute(next);
	}

	function followLink(event: MouseEvent, path: string) {
		if (event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
		event.preventDefault();
		navigate(path);
	}

	function restoreRoute() {
		const next = readRoute();
		const destination = history.state?.monadnsPosition ?? position + 1;
		if (history.state?.monadnsPosition == null) {
			history.replaceState({ ...history.state, monadnsPosition: destination }, "");
		}
		if (!canLeave(next)) {
			history.go(position - destination);
			return;
		}
		position = destination;
		showRoute(next);
	}
</script>

<svelte:head><title>{active.label} · MonaDNS</title></svelte:head>
<svelte:window
	onpopstate={restoreRoute}
	onbeforeunload={(e) => {
		if (dirty) e.preventDefault();
	}}
/>

{#snippet navigation(compact = false)}
	<Tooltip.Provider delayDuration={250}>
		<div class="flex h-full flex-col bg-sidebar">
			<div
				class="flex items-center gap-2.5 h-16 shrink-0 {compact
					? 'justify-center'
					: 'px-5'} border-b font-semibold tracking-tight text-xl"
			>
				<span class="bg-primary grid place-items-center size-8 rounded-[10px] text-primary-foreground">
					<Icon />
				</span>
				<span class={{ "sr-only": compact }}>MonaDNS</span>
				{#await version then release}
					{#if release}
						<span
							class={compact ? "sr-only" : "text-xs font-medium tracking-normal text-muted-foreground"}
						>
							v{release}
						</span>
					{/if}
				{/await}
			</div>
			<nav
				aria-label="Main"
				class="flex-1 overflow-y-auto p-3 {compact ? 'divide-y' : 'space-y-7 pt-7'}"
			>
				{#each groups as group}
					<div class={["space-y-1", { "py-3": compact }]}>
						<p class={compact ? "sr-only" : "text-xs font-medium px-3 text-muted-foreground mb-2"}>
							{group.name}
						</p>
						{#each group.links as link}
							<SidebarLink
								{compact}
								current={active === link}
								label={link.label}
								href={"#" + link.path}
								onclick={(event) => followLink(event, link.path)}
							>
								<link.icon class={compact ? "size-[18px]" : "size-[17px]"} />
							</SidebarLink>
						{/each}
					</div>
				{/each}
			</nav>
			<div class="border-t p-3">
				<SidebarLink {compact} external label="API reference" href="/swagger">
					<BookOpen />
				</SidebarLink>
				<SidebarLink {compact} external label="GitHub" href="https://github.com/LowderPlay/monadns">
					<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
						<path
							d="M12 .5a12 12 0 0 0-3.8 23.38c.6.1.82-.26.82-.58v-2.24c-3.34.73-4.04-1.42-4.04-1.42-.55-1.39-1.33-1.76-1.33-1.76-1.09-.75.08-.73.08-.73 1.2.09 1.84 1.24 1.84 1.24 1.07 1.84 2.81 1.31 3.5 1 .11-.78.42-1.31.76-1.61-2.67-.3-5.47-1.33-5.47-5.93 0-1.31.47-2.38 1.24-3.22-.12-.3-.54-1.52.12-3.18 0 0 1.01-.32 3.3 1.23a11.5 11.5 0 0 1 6 0c2.29-1.55 3.3-1.23 3.3-1.23.66 1.66.24 2.88.12 3.18a4.63 4.63 0 0 1 1.24 3.22c0 4.61-2.81 5.62-5.49 5.92.43.37.82 1.1.82 2.22v3.31c0 .32.22.69.83.58A12 12 0 0 0 12 .5Z"
						/>
					</svg>
				</SidebarLink>
			</div>
		</div>
	</Tooltip.Provider>
{/snippet}

<aside class="hidden md:block fixed inset-y-0 border-r {collapsed ? 'w-16' : 'w-56 lg:w-60'}">
	{@render navigation(collapsed)}
</aside>
<Dialog.Root bind:open={drawer}>
	<Dialog.Content class="left-0 top-0 h-dvh w-64 translate-x-0 translate-y-0 rounded-none p-0 block">
		<Dialog.Title class="sr-only">Navigation</Dialog.Title><Dialog.Description class="sr-only">
			Choose a MonaDNS page
		</Dialog.Description>
		{@render navigation()}
	</Dialog.Content>
</Dialog.Root>
<div class={collapsed ? "md:ml-16" : "md:ml-56 lg:ml-60"}>
	<header class="flex items-center h-16 gap-2 sm:gap-3 px-4 sm:px-7 border-b">
		<Button
			variant="ghost"
			size="icon"
			aria-label="Toggle navigation"
			onclick={() => {
				if (matchMedia("(min-width: 768px)").matches) collapsed = !collapsed;
				else drawer = true;
			}}
		>
			<PanelLeft />
		</Button>
		<span class="border-l pl-3 sm:pl-5 text-muted-foreground">MonaDNS</span><ChevronRight
			class="size-3.5 text-muted-foreground"
		/>
		<span class="font-medium truncate">{active.label}</span>
		<Button
			variant="ghost"
			size="icon"
			class="ml-auto"
			aria-label={dark ? "Use light theme" : "Use dark theme"}
			onclick={() => (dark = !dark)}
		>
			{#if dark}<Sun />{:else}<Moon />{/if}
		</Button>
		{#if auth.key}<Button variant="outline" aria-label="Log out" onclick={() => auth.logout()}>
				<LogOut /><span class="hidden sm:inline">Log out</span>
			</Button>{/if}
	</header>
	<main class="mx-auto max-w-[1080px] px-4 sm:px-8 lg:px-12 py-8 lg:py-10">
		{#if active.path === "settings"}
			<ConfigTab
				bind:dirty
				tab={route.tab}
				onTabChange={(tab) => navigate(tab === "general" ? "settings" : "settings/" + tab)}
			/>
		{:else}
			<active.page />
		{/if}
	</main>
</div>
<LoginOverlay />
<Toast />
