import { SvelteSet } from "svelte/reactivity";
import { api, type Config } from "./api";
import { toast } from "./toast_state.svelte";

interface PolicyActions<T> {
	title: () => string;
	key: (item: T) => string;
	fetch: () => Promise<T[]>;
	save: (item: T) => Promise<unknown>;
	afterLoad?: () => Promise<void>;
}

function message(error: unknown) {
	return error instanceof Error ? error.message : String(error);
}

export function createPolicyManager<T extends { interface?: string | null }>(
	actions: PolicyActions<T>,
) {
	const view = $state({
		config: null as Config | null,
		items: [] as T[],
		loading: true,
		adding: false,
		error: null as string | null,
	});
	const saving = new SvelteSet<string>();

	function report(action: string, error: unknown) {
		view.error = message(error);
		toast.error(`Failed to ${action}: ${view.error}`);
	}

	async function loadData() {
		view.loading = true;
		try {
			view.error = null;
			view.config ??= await api.getConfig();
			view.items = await actions.fetch();
			await actions.afterLoad?.();
		} catch (error) {
			report("load data", error);
		} finally {
			view.loading = false;
		}
	}

	async function add(item: T, reset: () => void) {
		if (view.adding) return;
		view.adding = true;
		try {
			await actions.save(item);
			reset();
			toast.success(`${actions.title()} added`);
			await loadData();
		} catch (error) {
			// A list may have been committed before its initial download failed.
			await loadData();
			report(`add ${actions.title().toLowerCase()}`, error);
		} finally {
			view.adding = false;
		}
	}

	async function remove(action: () => Promise<unknown>) {
		try {
			await action();
			toast.success(`${actions.title()} removed`);
			await loadData();
		} catch (error) {
			report(`remove ${actions.title().toLowerCase()}`, error);
		}
	}

	async function updateInterface(item: T, value: string | null) {
		if (item.interface !== value)
			await update(item, { ...item, interface: value }, "interface updated");
	}

	async function update(item: T, updated: T, message: string) {
		const key = actions.key(item);
		if (!key || saving.has(key)) return;

		view.items = view.items.map((row) => (actions.key(row) === key ? updated : row));
		saving.add(key);
		try {
			await actions.save(updated);
			view.error = null;
			toast.success(`${actions.title()} ${message}`);
		} catch (error) {
			view.items = view.items.map((row) => (actions.key(row) === key ? item : row));
			report(`update ${actions.title().toLowerCase()}`, error);
		} finally {
			saving.delete(key);
		}
	}

	return { view, saving, loadData, add, remove, updateInterface, update };
}
