<script lang="ts">
  import { ui } from "../lib/ui.svelte";
  import Icon from "./Icon.svelte";

  let dialog: HTMLDialogElement | undefined = $state();

  $effect(() => {
    if (ui.question && !dialog?.open) dialog?.showModal();
    else if (!ui.question && dialog?.open) dialog.close();
  });
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="confirm-title"
  aria-describedby="confirm-text"
  oncancel={(e) => {
    e.preventDefault();
    ui.question?.answer(false);
  }}
  onclose={() => ui.question?.answer(false)}
>
  {#if ui.question}
    <h2 id="confirm-title">{ui.question.title}</h2>
    <p id="confirm-text">{ui.question.text}</p>
    <div class="buttons">
      <button class="btn" type="button" onclick={() => ui.question?.answer(false)}>Annulla</button>
      <button
        class={["btn", ui.question.danger ? "danger" : "primary"]}
        type="button"
        onclick={() => ui.question?.answer(true)}>{ui.question.confirm}</button
      >
    </div>
  {/if}
</dialog>

<div class="toasts" role="status">
  {#each ui.toasts as toast (toast.id)}
    <div class={["toast", { bad: toast.tone === "error" }]}>
      <Icon name={toast.tone === "error" ? "alert" : "ok"} size={20} />
      <span>{toast.text}</span>
      <button type="button" aria-label="Chiudi il messaggio" onclick={() => ui.dismiss(toast.id)}>
        <Icon name="close" size={18} />
      </button>
    </div>
  {/each}
</div>

<style>
  dialog {
    width: min(26rem, calc(100vw - 2rem));
    padding: 1.25rem;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
  }

  dialog[open] {
    display: grid;
    gap: 0.75rem;
  }

  dialog::backdrop {
    background: rgb(5 15 15 / 55%);
  }

  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.625rem;
    margin-top: 0.5rem;
  }

  .toasts {
    position: fixed;
    z-index: 20;
    bottom: calc(5.5rem + var(--safe-bottom));
    left: 50%;
    display: grid;
    gap: 0.5rem;
    width: min(28rem, calc(100vw - 2rem));
    translate: -50%;
    pointer-events: none;
  }

  .toast {
    display: flex;
    align-items: center;
    gap: 0.625rem;
    padding: 0.25rem 0.25rem 0.25rem 1rem;
    border-radius: var(--radius-small);
    background: var(--text);
    color: var(--bg);
    font-weight: 500;
    pointer-events: auto;
  }

  .toast.bad {
    background: var(--bad);
    color: var(--surface);
  }

  .toast span {
    flex: 1;
    overflow-wrap: anywhere;
  }

  .toast button {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border: 0;
    background: transparent;
  }

  .toast button:focus-visible {
    outline-color: currentcolor;
    outline-offset: -4px;
  }
</style>
