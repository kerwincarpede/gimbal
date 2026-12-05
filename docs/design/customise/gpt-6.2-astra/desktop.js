/* Static entry points also work from file URLs. Hash selections share the live map. */
(() => {
  const $ = (selector) => document.querySelector(selector);
  const $$ = (selector) => [...document.querySelectorAll(selector)];
  const entry = document.body.dataset.page;
  const suffix = document.documentElement.dataset.theme === 'dark' ? '.dark.html' : '.html';
  let listeners;
  function activate() {
    listeners?.abort();
    listeners = new AbortController();
    window.onStudyEvent = (type, callback, capture = false) =>
      document.addEventListener(type, callback, { capture, signal: listeners.signal });
    window.initFixture();
    window.initScene();
    $$('[data-note]').forEach(button=>button.onclick=()=>$('.notes').scrollIntoView({block:'center'}));
    const page = document.body.dataset.page;
    const state = () => JSON.parse(window.name.slice(13));
    const guide = page === 'welcome' || page.startsWith('guide-');
    const names = () => guide ? (page === 'welcome' ? [] : state().starter?.length ? state().starter : [state().guideName || 'Writing']) : state().names;
    const map = $('.scene.map');
    if(map) {
      map.dataset.selection = page;
      const syncBar=()=>map.classList.toggle('hidden-bar',!state().bar);
      if(!guide && page!=='platform'){syncBar();window.onStudyEvent('change',syncBar);}
    }
    if(map && page==='guide-keys'){
      const showChord=()=>{
        const label=$('.lens .eyebrow');
        label.textContent='Switch keys · '+names()[0]+' · '+$('[data-record]').textContent;
      };
      showChord();
      window.onStudyEvent('keyup',showChord);
    }
    if(guide && $('.railtiles')) {
      $('.railtiles').replaceChildren(...names().map((name,i)=>{
        const row=document.createElement('span');
        row.className='railitem'; row.textContent=(i+1)+'　'+name;
        return row;
      }));
    }
    function drawGuide() {
      const groups = $$('.scene.map .mapchips');
      groups.forEach(group => group.replaceChildren());
      names().forEach((name,i) => {
        const display = i === 0 ? ($('#guide-display')?.value || state().preferred[name]) : null;
        const chip = document.createElement('span');
        chip.className = 'mapchip';
        chip.textContent = (i+1)+'　'+name;
        groups[Number(display === 'Built-in display')].append(chip);
      });
      const enabled = $('.inbody input[role=switch]')?.checked;
      groups.forEach((group,i)=>{
        const slots=map.querySelectorAll('.tinynums')[i];
        if(slots) slots.textContent=[...group.children].map(chip=>chip.textContent.split('　')[0]).join('　') || '—';
      });
      map.classList.toggle('guide-bar', page === 'guide-focus' ? state().bar : page === 'guide-bar' && enabled);
      map.classList.toggle('guide-mark', page === 'guide-focus' && enabled);
      map.dataset.guideLook = $('.inbody input[type=radio]:checked')?.value || 'Frame';
      $('.baredge')?.classList.toggle('baroff', !enabled);
    }
    if (guide && map) {
      map.classList.add('guided');
      if(page==='guide-keys' && state().chords?.[names()[0]]) $('[data-record]').textContent=state().chords[names()[0]];
      if ($('#guide-display')) $('#guide-display').value = state().preferred[names()[0]] || 'Studio Display';
      drawGuide();
      window.onStudyEvent('change',drawGuide);
    }
    $$('.keyslot').forEach((slot,i) => {
      const name = names()[i];
      slot.classList.toggle('free', !name);
      slot.querySelector('small').textContent = name || 'Free';
      if(name) slot.style.setProperty('--plate','var(--c'+[1,2,4,6][i%4]+')');
    });
    if (page === 'management') {
      const picker = $('#state-picker');
      function showState() {
        const opt = picker.selectedOptions[0];
        $('#state-heading').textContent = ['●','○','‖','◌','⚠','⚠','⚠','⚠','⚠','●'][picker.selectedIndex]+' '+opt.text;
        $('#state-reason').textContent = opt.dataset.reason;
        const action = $('#state-action');
        action.textContent = opt.dataset.action;
        action.hidden = !action.textContent;
        const mode = $('.inbody input:checked').value;
        map.dataset.state = mode==='Leader menu'?'leader':mode==='Accordion'?'accordion':['on','off','paused'][picker.selectedIndex] || 'on';
      }
      showState();
      window.onStudyEvent('change', () => {showState(); $('#switch-reason').textContent = $('#reason-picker').value;});
      $('#state-action').onclick=()=>{
        if([0,1,2,4,5,9].includes(picker.selectedIndex)){
          picker.selectedIndex=[0,9].includes(picker.selectedIndex)?2:0;
          showState();
        } else {
          const action=$('#state-action').textContent;
          $('#state-reason').textContent= action==='Check again'?'AeroSpace is still running.':action==='Open permissions'?'System Settings → Privacy & Security → Accessibility':'tiling.toml · Line 12 · expected a display name';
        }
      };
    }
    if (page === 'paused') map.dataset.state='paused';
    if (page === 'layout') window.onStudyEvent('change',()=>map.dataset.state=$('.inbody input:checked')?.value==='Accordion'?'accordion':'on');
    if (page === 'displays') {
      const assignment=$('.inbody .tablewrap');
      $('.left .lens').append(assignment);
      assignment.hidden=true;
      window.onStudyEvent('change',()=>{const table=$('[data-map-mode]:checked').value==='Assignment table';assignment.hidden=!table;map.hidden=table;});
    }
  }
  function route() {
    const [page, query=''] = location.hash.slice(1).split('?');
    if(page==='study-notes')return false;
    const target = window.desktopSelections[page || entry];
    if (!target) return false;
    const [html, notes, title] = target;
    const template=document.createElement('template');
    template.innerHTML=html;
    const map=$('.scene.map');
    if(map) {
      map.querySelector('.mapfold')?.remove();
      template.content.querySelector('.scene.map').replaceWith(map);
    }
    $('.studycontent').replaceChildren(template.content);
    $('.notes').outerHTML=notes;
    document.body.dataset.page=page||entry;
    document.body.classList.remove('inspecting');
    window.selectionSearch=page?query:location.search;
    $('.studybar span').textContent='DESKTOP STUDY　/　'+title;
    document.title=title+' · Nimble design study';
    $('[data-theme-link]').href=(page||entry)+(suffix==='.html'?'.dark.html':'.html');
    activate();
    const heading=$('.inbody h2');
    if(heading){heading.tabIndex=-1;heading.focus({preventScroll:true});}
    return true;
  }
  if(!location.hash || !route()) activate();
  document.addEventListener('click',event=>{
    const link=event.target.closest('a');
    if(!link||event.defaultPrevented||event.button||event.metaKey||event.ctrlKey||event.shiftKey||event.altKey||!window.desktopSelections[entry])return;
    const url=new URL(link.href);
    const file=url.pathname.split('/').pop();
    if(url.hash||!file.endsWith(suffix)||link.hasAttribute('data-theme-link'))return;
    const page=file.slice(0,-suffix.length);
    if(!window.desktopSelections[page])return;
    event.preventDefault();
    location.hash=page+url.search;
  });
  window.addEventListener('hashchange',route);
})();
