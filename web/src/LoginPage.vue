<script setup lang="ts">
import { ref } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { api, errorText, LOGIN_URL } from './api';
import { nextPage } from './next-page';

const route = useRoute();
const router = useRouter();
const password = ref('');
const visible = ref(false);
const busy = ref(false);
const error = ref('');

async function logIn(): Promise<void> {
  busy.value = true;
  error.value = '';

  try {
    await api(LOGIN_URL, { method: 'POST', json: { password: password.value } });
    await router.replace(nextPage(route.query.next));
  } catch (cause) {
    error.value = errorText(cause);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <main>
    <div class="login">
      <p class="login-brand"><img src="/patrol.svg" width="34" height="34" alt="" />PagePatrol</p>
      <form class="panel" @submit.prevent="logIn">
        <h1>Log in</h1>
        <label for="password">Password</label>
        <div class="password">
          <input
            id="password"
            v-model="password"
            :type="visible ? 'text' : 'password'"
            name="password"
            autocomplete="current-password"
            autofocus
            required
            :aria-invalid="!!error"
            aria-describedby="login-error"
          />
          <button class="btn" type="button" :aria-pressed="visible" @click="visible = !visible">
            {{ visible ? 'Hide' : 'Show' }}
          </button>
        </div>
        <p v-if="error" id="login-error" role="alert">{{ error }}</p>
        <button class="btn btn-primary" type="submit" :disabled="busy">{{ busy ? 'Logging in…' : 'Log in' }}</button>
      </form>
    </div>
  </main>
</template>

<style scoped>
main {
  display: grid;
  min-height: 100vh;
  min-height: 100dvh;
  place-items: center;
  padding: 24px 16px 12vh;
}
.login {
  width: min(360px, 100%);
}
.login-brand {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 10px;
  margin-bottom: 18px;
  font-size: 18px;
  font-weight: 650;
  letter-spacing: -0.02em;
}
form {
  display: grid;
  gap: 10px;
  padding: 20px;
  border-radius: 10px;
}
h1 {
  margin: 0 0 4px;
  font-size: 16px;
  font-weight: 650;
}
label {
  font-size: 12px;
  font-weight: 600;
}
.password {
  display: flex;
  gap: 7px;
}
input {
  flex: 1;
  min-width: 0;
  min-height: 38px;
  padding: 7px 10px;
  border: 1px solid var(--line-strong);
  border-radius: 6px;
  background: var(--panel);
}
[role='alert'] {
  color: var(--red);
  font-size: 12px;
}
.btn-primary {
  min-height: 38px;
  margin-top: 4px;
}
</style>
