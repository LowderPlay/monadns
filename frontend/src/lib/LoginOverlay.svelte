<script lang="ts">
	import { auth } from "./auth_state.svelte";
	import * as Dialog from "$lib/components/ui/dialog";
	import { Input } from "$lib/components/ui/input";
	import { Button } from "$lib/components/ui/button";

	let password = $state("");

	let pending = $state(false);
	let error = $state("");
	async function handleSubmit() {
		if (!password || pending) return;
		pending = true;
		try {
			const response = await fetch("/api/config", { headers: { "X-Api-Key": password } });
			if (!response.ok) throw new Error(response.status === 401 ? "Invalid API key" : "Login failed");
			auth.setKey(password);
			window.location.reload();
		} catch (e) {
			error = e instanceof Error ? e.message : "Login failed";
		} finally {
			pending = false;
		}
	}
</script>

{#if auth.needsLogin}<div class="fixed inset-0 z-40 bg-background"></div>{/if}
<Dialog.Root open={auth.needsLogin}>
	<Dialog.Content
		showCloseButton={false}
		escapeKeydownBehavior="ignore"
		interactOutsideBehavior="ignore"
		class="p-6"
	>
		<Dialog.Header>
			<Dialog.Title>Sign in to MonaDNS</Dialog.Title>
			<Dialog.Description>Enter the API password for this resolver.</Dialog.Description>
		</Dialog.Header>
		<form
			onsubmit={(e) => {
				e.preventDefault();
				void handleSubmit();
			}}
			class="space-y-4"
		>
			<label class="field">
				Password
				<Input type="password" autocomplete="current-password" bind:value={password} required />
			</label>
			{#if error}<p class="text-destructive" role="alert">{error}</p>{/if}
			<Button type="submit" class="w-full" disabled={pending}>
				{pending ? "Signing in…" : "Sign in"}
			</Button>
		</form>
	</Dialog.Content>
</Dialog.Root>
