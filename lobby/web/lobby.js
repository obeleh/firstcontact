'use strict';
const resetting = location.pathname === '/reset-password';
const hasLink = resetting || location.pathname === '/verify-email';
const forgot = document.querySelector('#forgot');
let linkToken = hasLink ? location.hash.slice(1) : '';
if (hasLink) history.replaceState(null, '', '/');

const dialog = document.querySelector('#auth');
const form = document.querySelector('#credentials');
const email = form.elements.email;
const password = form.elements.password;
const nickname = form.elements.nickname;
const profile = document.querySelector('#profile');
let playerName = '';
const submit = form.querySelector('button');
const message = document.querySelector('#message');
const alternate = document.querySelector('#switch');
const signin = document.querySelector('#signin');
const signup = document.querySelector('#signup');
const logout = document.querySelector('#logout');
const who = document.querySelector('#who');
let mode;
let sessionVersion = 0;
let pending;

async function accountRequest(path, body, signal) {
  const options = {signal, cache: 'no-store', redirect: 'error', mode: 'same-origin', referrerPolicy: 'same-origin'};
  if (body) Object.assign(options, {
    method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(body)
  });
  const result = await fetch('/v1/' + path, options);
  const data = await result.json().catch(() => ({}));
  if (!result.ok) throw new Error(data.error || 'Request failed. Please try again.');
  return data;
}

const feedbackCode = document.querySelector('#feedback-code');
const feedbackStatus = document.querySelector('#feedback-status');
feedbackCode.onclick = async () => {
  const version = sessionVersion;
  feedbackCode.disabled = true;
  feedbackStatus.hidden = false;
  feedbackStatus.textContent = 'Requesting a feedback code…';
  try {
    const {code} = await accountRequest('feedback-code', {});
    if (version !== sessionVersion) return;
    const value = document.createElement('code');
    value.textContent = code;
    const copy = document.createElement('button');
    copy.type = 'button';
    copy.textContent = 'Copy code';
    copy.onclick = async () => {
      try {
        await navigator.clipboard.writeText(code);
        copy.textContent = 'Copied!';
      } catch {
        window.getSelection().selectAllChildren(value);
        copy.textContent = 'Press Cmd/Ctrl+C';
      }
    };
    feedbackStatus.replaceChildren(value, ' ', copy,
      ' Use it within 24 hours. Press F8, add a note, then press Enter and paste the code. The game keeps it for an hour of reports. Reports are public.');
  } catch (error) {
    if (version === sessionVersion) feedbackStatus.textContent = error.message;
  } finally { feedbackCode.disabled = false; }
};

let mapAdmins = new Map();
// The game server's verdict on each staged upload, per server address (#181).
let mapPackages = new Map();
const activeMaps = new Map();

function stagedCheck(address, level) {
  const check = (mapPackages.get(address) || []).find(item => item.slug === level);
  if (!check || !check.revision) return '';
  const revision = check.revision.slice(0, 12);
  if (!check.ok) {
    return 'Server rejected staged ' + revision + ': ' + check.error +
      '. The current match is unchanged. Upload a fixed package; a restart would run the bundled ' + level + ' map.';
  }
  const active = activeMaps.get(address);
  if (active && active.revision === check.revision) return 'Staged ' + revision + ' is the active map.';
  return 'Server check passed for staged ' + revision + '. Switch to this map in F4 or F5. If it is already running, switch away and back to load the new version.';
}

async function awaitCheck(row, address, level, revision) {
  for (let attempt = 0; attempt < 15; attempt++) {
    await new Promise(resolve => setTimeout(resolve, 4000));
    try {
      const me = await accountRequest('me');
      mapPackages = new Map(Object.entries(me.mapPackages || {}));
    } catch {
      continue;
    }
    mapControls(row, address);
    if ((mapPackages.get(address) || []).some(item => item.slug === level && item.revision === revision)) {
      row.querySelector('.map-admin [role=status]').textContent = '';
      return;
    }
  }
}

function mapControls(row, address) {
  const panel = row.querySelector('.map-admin');
  const level = mapAdmins.get(address);
  panel.hidden = !level;
  panel.querySelector('.check').textContent = level ? stagedCheck(address, level) : '';
  if (!level) {
    panel.open = false;
    panel.querySelector('form').reset();
    panel.querySelector('[role=status]').textContent = '';
    return;
  }
  panel.querySelector('.note').textContent =
    'Choose ' + level + '.map.json or a ZIP with assets/maps/' + level +
    '.map.json and a self-contained GLB under assets/ if referenced. Joining players receive the layout and scene. After validation, select the map in F4 or F5.';
  panel.querySelector('form').onsubmit = async event => {
    event.preventDefault();
    const button = panel.querySelector('button');
    const status = panel.querySelector('[role=status]');
    const file = panel.querySelector('input').files[0];
    if (!file || button.disabled) return;
    const raw = file.name.toLowerCase().endsWith('.map.json');
    if (!raw && !file.name.toLowerCase().endsWith('.zip')) {
      status.textContent = 'Select a .map.json or .zip file.';
      return;
    }
    if (file.size > (raw ? 8 : 128) * 1024 ** 2) {
      status.textContent = 'Maximum size is 8 MiB for JSON or 128 MiB for ZIP.';
      return;
    }
    button.disabled = true;
    status.textContent = 'Uploading package…';
    try {
      const result = await fetch('/v1/map-package', {
        method: 'POST', mode: 'same-origin', redirect: 'error', body: file,
        headers: {'Content-Type': raw ? 'application/json' : 'application/zip', 'X-Game-Server': address}
      });
      const data = await result.json();
      if (!result.ok) throw new Error(data.error || 'Upload failed.');
      status.textContent = 'Staged ' + data.revision.slice(0, 12) + '. Current match unchanged. Waiting for the server to check it…';
      panel.querySelector('form').reset();
      awaitCheck(row, address, level, data.revision);
    } catch (error) {
      status.textContent = error.message;
    } finally {
      button.disabled = false;
    }
  };
}

function showSession(address, name, permissions = {}, packages = {}) {
  mapAdmins = new Map(Object.entries(permissions));
  mapPackages = new Map(Object.entries(packages || {}));
  rows.forEach(mapControls);
  feedbackCode.hidden = !address;
  feedbackStatus.hidden = true;
  feedbackStatus.textContent = '';
  playerName = name || '';
  profile.hidden = !address;
  profile.textContent = playerName ? 'Edit nickname' : 'Choose nickname';
  sessionVersion++;
  document.querySelectorAll('article .join').forEach(labelJoin);
  who.textContent = address ? (playerName ? 'Playing as ' + playerName : 'Signed in as ' + address) : 'No account needed to download or play.';
  signin.hidden = signup.hidden = Boolean(address);
  logout.hidden = !address;
}

function openAccount(next) {
  mode = next;
  const choosing = next === 'verify' || next === 'reset';
  const address = email.value;
  if (!choosing) linkToken = '';
  const titles = {forgot: 'Forgot password?', reset: 'Reset password', nickname: profile.textContent, signup: 'Create account', login: 'Sign in', verify: 'Choose a password'};
  const help = {
    nickname: 'Use 3–20 letters or numbers, with optional underscores and hyphens. Use Join here to show your nickname in the HUD, chat and scoreboard. Terminal and in-game connections play as guests.',
    signup: 'Enter your email to receive a verification link. You’ll choose a password after verification.',
    login: 'Sign in to your lobby account. You can also download and play without signing in.',
    forgot: 'Enter the email address you use to sign in. The reset link expires in 30 minutes.',
    reset: 'Choose a new password of 12 to 128 characters. This will sign you out on all devices.',
    verify: 'Use 12 to 128 characters to finish setting up your account.'
  };
  document.querySelector('#form-title').textContent = titles[next];
  document.querySelector('#instructions').textContent = help[next];
  message.textContent = '';
  form.reset();
  form.hidden = false;
  email.parentElement.hidden = email.disabled = choosing || next === 'nickname';
  if (next === 'forgot') email.value = address;
  forgot.hidden = next !== 'login';
  nickname.parentElement.hidden = nickname.disabled = next !== 'nickname';
  if (!nickname.disabled) nickname.value = playerName;
  alternate.hidden = next === 'nickname';
  password.parentElement.hidden = password.disabled = next === 'forgot' || next === 'signup' || next === 'nickname';
  password.autocomplete = choosing ? 'new-password' : 'current-password';
  submit.textContent = next === 'forgot' ? 'Send reset link' : next === 'reset' ? 'Reset password' :
    next === 'nickname' ? 'Save nickname' : next === 'signup' ? 'Send verification link' :
    next === 'verify' ? 'Finish registration' : 'Sign in';
  alternate.textContent = next === 'signup' || next === 'forgot' ? 'Sign in instead' :
    choosing ? 'Request a new link' : 'Create account';
  forgot.disabled = alternate.disabled = submit.disabled = false;
  if (!dialog.open) dialog.showModal();
  (!nickname.disabled ? nickname : email.disabled ? password : email).focus();
}

profile.onclick = () => openAccount('nickname');
signin.onclick = () => openAccount('login');
signup.onclick = () => openAccount('signup');
forgot.onclick = () => openAccount('forgot');
alternate.onclick = () => openAccount({signup: 'login', forgot: 'login', reset: 'forgot'}[mode] || 'signup');
document.querySelector('#close').onclick = () => dialog.close();
dialog.onclose = () => {
  pending?.abort();
  pending = null;
  form.reset();
  linkToken = '';
};

form.onsubmit = async event => {
  event.preventDefault();
  if (pending) return;
  const choosing = mode === 'verify' || mode === 'reset';
  if (choosing) {
    const length = Array.from(password.value).length;
    if (length < 12 || length > 128) {
      message.textContent = 'Your password must be 12 to 128 characters long.';
      return;
    }
  }
  const body = mode === 'nickname' ? {nickname: nickname.value.trim()} : choosing ? {token: linkToken} : {email: email.value.trim()};
  if (!password.disabled) body.password = password.value;
  message.textContent = 'Please wait…';
  forgot.disabled = alternate.disabled = submit.disabled = true;
  const controller = new AbortController();
  pending = controller;
  try {
    const data = await accountRequest(mode, body, controller.signal);
    if (controller.signal.aborted) return;
    if (mode === 'reset') {
      showSession(null, null);
      showClan({});
      openAccount('login');
      message.textContent = 'Password changed. Sign in with your new password.';
    } else if (mode === 'forgot') {
      form.hidden = true;
      message.textContent = 'If an account exists for this address, check your inbox and spam folder for a reset link.';
    } else if (mode === 'signup') {
      form.hidden = true;
      message.textContent = 'If this address can be registered, a verification link will arrive by email. Check your spam folder too.';
    } else {
      if (!data.email) throw new Error('Unable to confirm your session.');
      showSession(data.email, data.nickname, data.mapAdmin, data.mapPackages);
      const version = sessionVersion;
      accountRequest('me').then(me => {
        if (version === sessionVersion) {
          showSession(me.email, me.nickname, me.mapAdmin, me.mapPackages);
          showClan(me);
        }
      }).catch(() => {});
      if (!data.nickname) openAccount('nickname');
      else dialog.close();
    }
  } catch (error) {
    if (!controller.signal.aborted) message.textContent = error.message;
  } finally {
    if (pending === controller) {
      pending = null;
      password.value = '';
      forgot.disabled = alternate.disabled = submit.disabled = false;
    }
  }
};

logout.onclick = async () => {
  logout.disabled = true;
  try {
    await accountRequest('logout', {});
    showSession(null);
    showClan({});
  } catch {
    who.textContent = 'Could not sign out. Please try again.';
  } finally {
    logout.disabled = false;
  }
};

if (hasLink) {
  if (resetting) openAccount(linkToken ? 'reset' : 'forgot');
  else openAccount(linkToken ? 'verify' : 'signup');
  if (!linkToken) message.textContent = 'Missing link. Request a new one.';
}
const sessionReady = accountRequest('me').then(data => {
  if (!sessionVersion) {
    showSession(data.email, data.nickname, data.mapAdmin, data.mapPackages);
    showClan(data);
  }
}).catch(() => {});

const clanIntro = document.querySelector('#clan-intro');
const clanInvites = document.querySelector('#clan-invites');
const clanCreate = document.querySelector('#clan-create');
const clanInvite = document.querySelector('#clan-invite');
const clanStatus = document.querySelector('#clan-status');
const clanList = document.querySelector('#clan-list');
const ranks = {leader: 'Leader', officer: 'Officer', member: 'Member'};
let myClan = null;
let clans = [];

function showClan(me) {
  myClan = me.clan || null;
  const named = Boolean(me.email && me.nickname);
  clanIntro.textContent = !me.email ? 'Sign in and choose a nickname to create or join a clan.' :
    !me.nickname ? 'Choose a nickname before you create or join a clan.' :
    myClan ? 'You are ' + ranks[myClan.role].toLowerCase() + ' of ' + myClan.name + ' [' + myClan.tag + ']. ' +
      (myClan.canSchedule ? 'You can invite players and schedule matches for your clan.' :
        'Your leader and officers invite players and schedule matches.') :
    'Create a clan, or accept an invitation from a clan leader or officer. Your clan stays the same whichever side you play in a round.';
  clanCreate.hidden = !named || Boolean(myClan);
  clanInvite.hidden = !myClan;
  clanInvite.querySelector('label').hidden = clanInvite.querySelector('[type=submit]').hidden = !myClan?.canSchedule;
  fixturePropose.hidden = !myClan?.canSchedule;
  clanInvites.replaceChildren(...(named ? me.clanInvites || [] : []).map(invite => {
    const row = document.createElement('div');
    row.className = 'invite';
    const text = document.createElement('p');
    text.textContent = 'Invitation to join ' + invite.name + ' [' + invite.tag + ']' +
      (myClan ? '. Leave your clan to accept.' : '');
    const accept = clanButton('Accept', {action: 'accept', tag: invite.tag});
    accept.disabled = Boolean(myClan);
    row.append(text, accept, clanButton('Decline', {action: 'decline', tag: invite.tag}));
    return row;
  }));
  renderClans();
  renderOpponents();
  renderFixtures();
  renderLadder();
}

async function clanAction(body, button) {
  if (button) button.disabled = true;
  clanStatus.textContent = 'Please wait…';
  const version = sessionVersion;
  try {
    await accountRequest('clan', body);
    if (version !== sessionVersion) return;
    clanStatus.textContent = '';
    showClan(await accountRequest('me'));
    loadClans();
    loadFixtures();
    return true;
  } catch (error) {
    if (version === sessionVersion) clanStatus.textContent = error.message;
  } finally {
    if (button) button.disabled = false;
  }
}

function clanButton(label, body, confirmText) {
  const button = document.createElement('button');
  button.type = 'button';
  button.textContent = label;
  button.onclick = () => {
    if (!confirmText || confirm(confirmText)) clanAction(body, button);
  };
  return button;
}

function renderClans() {
  clanList.replaceChildren(...clans.map(clan => {
    const own = myClan && clan.tag === myClan.tag;
    const card = document.createElement('div');
    card.className = own ? 'clan own' : 'clan';
    const title = document.createElement('h3');
    const tag = document.createElement('span');
    tag.textContent = '[' + clan.tag + ']';
    title.append(clan.name, tag);
    const roster = document.createElement('ul');
    for (const member of clan.members) {
      const row = document.createElement('li');
      const rank = document.createElement('span');
      rank.className = member.canSchedule ? 'rank schedules' : 'rank';
      rank.textContent = ranks[member.role];
      rank.title = member.canSchedule ? 'Can schedule clan matches' : '';
      const name = document.createElement('strong');
      name.textContent = member.nickname;
      row.append(rank, name);
      const self = member.nickname.toLowerCase() === playerName.toLowerCase();
      if (own && !self) {
        const target = {nickname: member.nickname};
        if (myClan.role === 'leader') {
          row.append(member.role === 'officer'
            ? clanButton('Demote', {action: 'demote', ...target})
            : clanButton('Make officer', {action: 'promote', ...target}),
          clanButton('Make leader', {action: 'transfer', ...target},
            'Make ' + member.nickname + ' leader? You will become an officer.'));
        }
        if (myClan.role === 'leader' || (myClan.role === 'officer' && member.role === 'member')) {
          row.append(clanButton('Remove', {action: 'remove', ...target},
            'Remove ' + member.nickname + ' from ' + clan.name + '?'));
        }
      }
      roster.append(row);
    }
    card.append(title, roster);
    return card;
  }));
  if (!clans.length) {
    const empty = document.createElement('p');
    empty.className = 'note';
    empty.textContent = 'No clans yet.';
    clanList.append(empty);
  }
}

async function loadClans() {
  try {
    clans = (await accountRequest('clans')).clans;
    renderClans();
    renderOpponents();
  } catch {}
}

const fixturePropose = document.querySelector('#fixture-propose');
const fixtureStatus = document.querySelector('#fixture-status');
const fixtureList = document.querySelector('#fixture-list');
const statuses = {proposed: 'Awaiting agreement', agreed: 'Agreed', declined: 'Declined', cancelled: 'Cancelled'};
let fixtures = [];

function localTime(value) {
  return new Date(value).toLocaleString(undefined, {
    weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit', timeZoneName: 'short'
  });
}

function renderOpponents() {
  const select = fixturePropose.elements.opponent;
  const chosen = select.value;
  select.replaceChildren(...clans.filter(clan => clan.tag !== myClan?.tag)
    .map(clan => new Option(clan.name + ' [' + clan.tag + ']', clan.tag)));
  if ([...select.options].some(option => option.value === chosen)) select.value = chosen;
}

async function fixtureAction(body, button) {
  if (button) button.disabled = true;
  fixtureStatus.textContent = 'Please wait…';
  const version = sessionVersion;
  try {
    fixtures = (await accountRequest('fixture', body)).fixtures;
    if (version !== sessionVersion) return;
    fixtureStatus.textContent = '';
    renderFixtures();
    loadLadder();
    return true;
  } catch (error) {
    if (version === sessionVersion) fixtureStatus.textContent = error.message;
  } finally {
    if (button) button.disabled = false;
  }
}

function fixtureButton(label, body, confirmText) {
  const button = document.createElement('button');
  button.type = 'button';
  button.textContent = label;
  button.onclick = () => {
    if (!confirmText || confirm(confirmText)) fixtureAction(body, button);
  };
  return button;
}

function timeInput() {
  const input = document.createElement('input');
  input.type = 'datetime-local';
  input.required = true;
  input.setAttribute('aria-label', 'New start time in your time zone');
  return input;
}

function renderFixtures() {
  const tag = myClan?.tag;
  fixtureList.replaceChildren(...fixtures.map(fixture => {
    const ours = tag && (fixture.home.tag === tag || fixture.away.tag === tag);
    const manage = ours && myClan.canSchedule && (fixture.status === 'proposed' || fixture.status === 'agreed');
    const card = document.createElement('div');
    card.className = ours ? 'fixture own' : 'fixture';
    const title = document.createElement('h4');
    title.textContent = fixture.home.name + ' [' + fixture.home.tag + '] vs ' + fixture.away.name + ' [' + fixture.away.tag + ']';
    const kind = document.createElement('span');
    kind.className = 'kind';
    kind.textContent = fixture.ranked ? 'Ranked' : 'Friendly';
    title.append(kind);
    const when = document.createElement('div');
    when.className = fixture.status === 'agreed' ? 'when' : 'when open';
    when.textContent = statuses[fixture.status] + (fixture.starts ? ' · ' + localTime(fixture.starts) : '');
    card.append(title, when);
    const note = text => {
      const line = document.createElement('p');
      line.textContent = text;
      card.append(line);
    };
    if (fixture.proposed) note('[' + fixture.proposedBy + '] proposes ' + localTime(fixture.proposed) + '.');
    const result = fixture.result;
    if (result) {
      const change = result.ratingChange;
      const signed = value => (value > 0 ? '+' : value < 0 ? '−' : '±') + Math.abs(value);
      note((result.forfeitBy ? '[' + result.forfeitBy + '] forfeited' :
        'Result ' + fixture.home.tag + ' ' + result.home + ' – ' + result.away + ' ' + fixture.away.tag) +
        (result.confirmed ? ' · counted' : result.disputed ? ' · disputed, latest report by [' + result.reportedBy + ']' :
          ' · reported by [' + result.reportedBy + '], awaiting confirmation') +
        (change == null ? '' : ' · ' + fixture.home.tag + ' ' + signed(change) + ', ' + fixture.away.tag + ' ' + signed(-change)));
    }
    if (!manage) return card;
    const id = String(fixture.id);
    const actions = document.createElement('div');
    actions.className = 'row';
    if (fixture.proposed && fixture.proposedBy !== tag) {
      actions.append(fixtureButton('Accept time', {action: 'accept', id}),
        fixtureButton('Decline', {action: 'decline', id}));
    }
    if (!result) {
      const input = timeInput();
      const move = document.createElement('button');
      move.type = 'button';
      move.textContent = 'Propose new time';
      move.onclick = () => {
        if (!input.value) return input.reportValidity();
        fixtureAction({action: 'reschedule', id, starts: new Date(input.value).toISOString()}, move);
      };
      actions.append(input, move, fixtureButton('Cancel match', {action: 'cancel', id},
        'Cancel this match? Both clans receive a calendar cancellation if it was agreed.'));
    }
    if (fixture.status === 'agreed' && !result?.confirmed) {
      actions.append(fixtureButton('Forfeit', {action: 'forfeit', id},
        'Forfeit this match? It counts as a loss for your clan' + (fixture.ranked ? ' and changes both ratings.' : '.')));
    }
    if (actions.childElementCount) card.append(actions);
    const started = fixture.status === 'agreed' && new Date(fixture.starts) <= new Date();
    if (started && !result?.confirmed) {
      const scores = document.createElement('div');
      scores.className = 'row';
      const score = side => {
        const input = document.createElement('input');
        input.type = 'number';
        input.min = '0';
        input.max = '999';
        input.setAttribute('aria-label', side + ' score');
        return input;
      };
      const home = score(fixture.home.tag), away = score(fixture.away.tag);
      const report = document.createElement('button');
      report.type = 'button';
      report.textContent = result ? 'Correct score' : 'Report score';
      report.onclick = () => {
        if (home.value === '' || away.value === '') return;
        fixtureAction({action: 'report', id, home: home.value, away: away.value}, report);
      };
      scores.append(fixture.home.tag, home, away, fixture.away.tag, report);
      if (result && result.reportedBy !== tag) scores.append(fixtureButton('Confirm result', {action: 'confirm', id}));
      card.append(scores);
    }
    return card;
  }));
  if (!fixtures.length) {
    const empty = document.createElement('p');
    empty.className = 'note';
    empty.textContent = 'No clan matches scheduled.';
    fixtureList.append(empty);
  }
}

async function loadFixtures() {
  try {
    fixtures = (await accountRequest('fixtures')).fixtures;
    renderFixtures();
  } catch {}
}

fixturePropose.onsubmit = async event => {
  event.preventDefault();
  const fields = fixturePropose.elements;
  if (await fixtureAction({action: 'propose', opponent: fields.opponent.value,
    starts: new Date(fields.starts.value).toISOString(), friendly: fields.friendly.checked ? '1' : '0'}, fixturePropose.querySelector('button'))) {
    fixturePropose.reset();
    renderOpponents();
  }
};
loadFixtures();

const ladderRows = document.querySelector('#ladder tbody');
let ladder = [];

function renderLadder() {
  ladderRows.replaceChildren(...ladder.map((entry, index) => {
    const row = document.createElement('tr');
    if (entry.tag === myClan?.tag) row.className = 'own';
    const cell = value => {
      const td = document.createElement('td');
      td.append(value);
      return td;
    };
    const tag = document.createElement('span');
    tag.className = 'tag';
    tag.textContent = '[' + entry.tag + ']';
    const name = cell(entry.name);
    name.append(tag);
    row.append(cell(String(index + 1)), name, cell(String(entry.rating)), cell(String(entry.played)),
      cell(entry.won + '–' + entry.drawn + '–' + entry.lost));
    return row;
  }));
}

async function loadLadder() {
  try {
    ladder = (await accountRequest('ladder')).ladder;
    renderLadder();
  } catch {}
}
loadLadder();

clanCreate.onsubmit = async event => {
  event.preventDefault();
  const fields = clanCreate.elements;
  if (await clanAction({action: 'create', name: fields.name.value.trim(), tag: fields.tag.value.trim()},
    clanCreate.querySelector('button'))) clanCreate.reset();
};
clanInvite.onsubmit = async event => {
  event.preventDefault();
  const nickname = clanInvite.elements.nickname.value.trim();
  if (await clanAction({action: 'invite', nickname}, clanInvite.querySelector('[type=submit]'))) {
    clanInvite.reset();
    clanStatus.textContent = 'Invited ' + nickname + '. They can accept from this page.';
  }
};
document.querySelector('#clan-leave').onclick = event => {
  const text = myClan?.role === 'leader' ? 'Leave ' + myClan.name + '? If you are the last member, the clan is disbanded.'
    : 'Leave ' + (myClan?.name || 'your clan') + '?';
  if (confirm(text)) clanAction({action: 'leave'}, event.currentTarget);
};
loadClans();


const platforms = {
  'windows-x64': 'Windows · 64-bit',
  'macos-arm64': 'macOS · Apple silicon',
  'macos-x64': 'macOS · Intel',
};
const preferred = /Mac/.test(navigator.platform) ? 'macos-arm64' : 'windows-x64';
const list = document.querySelector('#servers');
const statusLine = document.querySelector('#status');
const refresh = document.querySelector('#refresh');
const rows = new Map();

function matchingDownload(server, platform) {
  if (!Object.hasOwn(platforms, platform) || !/^[a-f0-9]{40}$/.test(server.revision)) return null;
  const url = 'https://github.com/obeleh/firstcontact/releases/download/' +
    'preview-' + server.revision + '/first-contact-' + platform + '.zip';
  return server.downloads?.[platform] === url ? url : null;
}

function updateDownload(row, server) {
  const button = row.querySelector('.download a');
  const url = matchingDownload(server, row.querySelector('select').value);
  if (url) {
    button.href = url;
    button.removeAttribute('aria-disabled');
  } else {
    button.removeAttribute('href');
    button.setAttribute('aria-disabled', 'true');
  }
  row.querySelector('.download .note').textContent = url ? 'ZIP archive · Matches this server' :
    server.revision ? 'Matching download pending. This page checks automatically.' :
      'No version reported. Downloads unavailable.';
}

function safeAddress(address) {
  return typeof address === 'string' && /^[a-z0-9][a-z0-9.-]*:[1-9][0-9]{0,4}$/i.test(address)
    && !/\s/.test(address) && Number(address.split(':')[1]) <= 65535;
}

function labelJoin(join) {
  const named = playerName && join.dataset.names === 'true';
  join.firstChild.textContent = named ? 'Join as ' + playerName + ' ' : 'Join as guest ';
}

function createRow(server) {
  const row = document.querySelector('#row').content.firstElementChild.cloneNode(true);
  const select = row.querySelector('select');
  for (const [platform, label] of Object.entries(platforms)) {
    select.add(new Option(label, platform));
  }
  select.value = preferred;
  row.querySelector('code').textContent = server.address;
  const feedback = row.querySelector('.feedback');
  const safe = safeAddress(server.address);
  const copy = row.querySelector('.copy');
  const command = row.querySelector('.command');
  command.disabled = !safe;
  const connect = () => (select.value === 'windows-x64' ? '.\\first-contact.exe' : './first-contact') +
    ' --connect ' + server.address;
  function enableCopy(button, getValue) {
    const label = button.textContent;
    let timer;
    button.onclick = async () => {
      const value = getValue();
      feedback.replaceChildren();
      try {
        await navigator.clipboard.writeText(value);
        button.textContent = 'Copied!';
      } catch {
        const code = document.createElement('code');
        code.textContent = value;
        feedback.append(code);
        window.getSelection().selectAllChildren(code);
        button.textContent = 'Press Ctrl/Cmd+C';
      }
      clearTimeout(timer);
      timer = setTimeout(() => { button.textContent = label; }, 2000);
    };
  }
  enableCopy(copy, () => server.address);
  enableCopy(command, connect);
  row.querySelector('.join').onclick = async event => {
    if (!event.currentTarget.hasAttribute('href')) return;
    event.preventDefault();
    const target = event.currentTarget;
    await sessionReady;
    if (!target.isConnected || !target.hasAttribute('href')) return;
    if (playerName && target.dataset.names === 'true') {
      const session = sessionVersion;
      feedback.textContent = 'Joining as ' + playerName + '…';
      try {
        const {ticket} = await accountRequest('join', {address: server.address});
        if (session !== sessionVersion || !target.isConnected || !target.hasAttribute('href')) return;
        location.href = target.href + '?ticket=' + encodeURIComponent(ticket);
      } catch (error) {
        feedback.textContent = error.message;
        return;
      }
    } else {
      location.href = target.href;
    }
    const link = document.createElement('a');
    link.href = '#setup';
    link.textContent = 'Enable browser joining';
    link.onclick = () => { document.querySelector('#setup').open = true; };
    feedback.replaceChildren('Game didn’t open? ', link);
  };
  list.append(row);
  return row;
}

function render(servers) {
  const live = new Set(servers.map(server => server.address));
  for (const [address, row] of rows) {
    if (!live.has(address)) {
      row.remove();
      rows.delete(address);
    }
  }
  for (const server of servers) {
    const row = rows.get(server.address) || createRow(server);
    rows.set(server.address, row);
    row.querySelector('h3').textContent = server.name;
    const occupancy = row.querySelector('.population');
    const full = server.players >= server.capacity;
    const join = row.querySelector('.join');
    join.dataset.names = String(server.nicknames === true);
    labelJoin(join);
    if (full || !safeAddress(server.address)) {
      join.removeAttribute('href');
      join.setAttribute('aria-disabled', 'true');
    } else {
      join.href = 'firstcontact://join/' + server.address;
      join.removeAttribute('aria-disabled');
    }
    occupancy.classList.toggle('full', full);
    occupancy.textContent = (full ? 'Full' : 'Online') + '  /  ' +
      server.players + ' of ' + server.capacity + ' players';
    const build = row.querySelector('.build');
    const buildId = server.revision ? 'Build ' + server.revision.slice(0, 8) : 'Build unknown';
    build.textContent = server.version ? 'Version ' + server.version + ' · ' + buildId : buildId;
    build.title = server.revision || '';
    // The map the server is actually running, not the one last uploaded (#181).
    const activeMap = row.querySelector('.active-map');
    if (server.map) activeMaps.set(server.address, server.map);
    else activeMaps.delete(server.address);
    activeMap.hidden = !server.map;
    activeMap.textContent = server.map
      ? 'Map ' + server.map.slug + ' · ' + server.map.source + ' ' + server.map.revision.slice(0, 12) : '';
    activeMap.title = server.map ? server.map.revision : '';
    mapControls(row, server.address);
    row.querySelector('select').onchange = () => {
      row.querySelector('.feedback').replaceChildren();
      updateDownload(row, server);
    };
    updateDownload(row, server);
  }
}

async function loadServers() {
  if (refresh.disabled) return;
  refresh.disabled = true;
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 8000);
  try {
    const response = await fetch('/v1/servers', {cache: 'no-store', signal: controller.signal});
    if (!response.ok) throw new Error();
    const {servers} = await response.json();
    render(servers);
    statusLine.textContent = servers.length
      ? 'Updated ' + new Date().toLocaleTimeString() + ' · Refreshes every 10 seconds'
      : 'No servers online. Checking again in 10 seconds.';
  } catch {
    render([]);
    statusLine.textContent = 'Lobby unavailable. Retrying in 10 seconds.';
  } finally {
    clearTimeout(timeout);
    refresh.disabled = false;
  }
}

refresh.addEventListener('click', loadServers);
loadServers();
setInterval(loadServers, 10000);
