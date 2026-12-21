"use strict";
(function(){
  const invoke=window.__TAURI__.core.invoke, isWindows=/Win/.test(navigator.platform||navigator.userAgent);
  const back=document.getElementById("back-to-chat");const single=isWindows||!!window.__ZEPH_SINGLE__;back.hidden=!single;
  let diagnosticsBusy=false, timer, closing=false;
  // Everything saves by itself except the proxy, which waits for Apply.
  async function close(){
    if(closing)return;closing=true;
    try{
      if(!await settleSaves())return;
      if(proxyDirty() && !await Dlg.confirm("As alterações do proxy ainda não foram aplicadas.",{title:"Voltar sem aplicar?",okLabel:"Voltar"}))return;
      await invoke("close_app_panel");
    }finally{closing=false;}
  }
  back.onclick=close;
  // Esc on an open list only closes that list. Engines without :open throw here.
  const listOpen=()=>{try{return !!document.querySelector("select:open");}catch{return false;}};
  document.addEventListener("keydown",e=>{if(e.key==="Escape" && !listOpen() && !document.querySelector('.dlg-backdrop,dialog[open],.account-actions[data-open=true]') && !e.defaultPrevented){e.preventDefault();close();}});
  const names={pending:"Aguardando envio",submitted:"Enviada ao Windows; exibição não confirmada",failed:"Falha no envio",suppressed:"Não enviada",activated:"Aviso aberto",dismissed:"Aviso encerrado"};
  const reasons={locked:"Aplicativo bloqueado",notifications_disabled:"Notificações desativadas",foreground_disabled:"Avisos em primeiro plano desativados",active_chat_disabled:"Conversa ativa",muted:"Conversa silenciada",mute_state_unknown:"Silenciamento não confirmado",windows_rejected:"Windows recusou o envio"};
  function row(title,text){const r=document.createElement("div");r.className="row";const t=document.createElement("span");t.className="row-text";const strong=document.createElement("span");strong.className="row-title";strong.textContent=title;const small=document.createElement("span");small.className="row-subtitle";small.textContent=text;t.append(strong,small);r.appendChild(t);return r;}
  async function diagnostics(){
    if(diagnosticsBusy||document.hidden)return;diagnosticsBusy=true;
    try{
      const d=await invoke("notification_diagnostics"), routes=document.getElementById("route-status"),history=document.getElementById("notification-history");
      routes.replaceChildren();history.replaceChildren();
      for(const a of d.accounts){const adapter=d.adapters["wa-"+a.id];routes.appendChild(row(a.name,t(d.native[a.id]?"Captura nativa ativa":"Captura nativa indisponível; ponte alternativa")+" · "+t(adapter?.mounted?"Controles integrados":"Acesso pelo menu da janela")+" · "+t(adapter?.detector?"Detector adicional disponível quando houver sinais confiáveis":"Aguardando conversa compatível")));}
      for(const n of d.recent.slice(0,20)){const account=d.accounts.find(a=>a.id===n.account_id)?.name||"Zeph";history.appendChild(row(new Date(n.time*1000).toLocaleTimeString(I18n.locale())+" · "+account,t(names[n.status]||n.status)+(n.reason?" — "+t(reasons[n.reason]||n.reason):"")));}
      if(!d.recent.length)history.appendChild(row("Nenhum aviso registrado","Os próximos eventos aparecerão aqui durante esta execução."));
      const rec=document.getElementById("activity-recording");if(rec&&document.activeElement!==rec)rec.checked=d.recording!==false;
      document.documentElement.dataset.version=d.version;
    }catch(e){document.getElementById("diagnostic-note").textContent=String(e);}finally{diagnosticsBusy=false;}
  }
  document.getElementById("activity-recording").addEventListener("change",async e=>{try{await invoke("set_activity_recording",{enabled:e.target.checked});}catch(err){document.getElementById("diagnostic-note").textContent=String(err);}await diagnostics();});
  document.getElementById("clear-activity").onclick=async()=>{try{await invoke("clear_activity_log");}catch(err){document.getElementById("diagnostic-note").textContent=String(err);}await diagnostics();};
  document.getElementById("test-notification").onclick=async()=>{try{document.getElementById("diagnostic-note").textContent=await invoke("test_notification");await diagnostics();}catch(e){document.getElementById("diagnostic-note").textContent=String(e);}};
  document.getElementById("windows-notifications").onclick=()=>invoke("open_notification_settings").catch(e=>{document.getElementById("diagnostic-note").textContent=String(e);});
  if(!isWindows){document.getElementById("windows-notifications").hidden=true;}
  const paths={
    inicio:'M4 4h7v9H4z M13 4h7v5h-7z M13 11h7v9h-7z M4 15h7v5H4z',
    contas:'M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8z M2 21c0-4 3-7 7-7s7 3 7 7 M16 4a4 4 0 0 1 0 7 M18 14c2.500 1 4 3.500 4 7',
    avisos:'M6 16V10a6 6 0 0 1 12 0v6l2 2H4z M10 21h4',
    visual:'M3 8c4-3 7 3 11 0s5-1 7-2 M3 13c4-3 7 3 11 0s5-1 7-2 M3 18c4-3 7 3 11 0s5-1 7-2',
    privacidade:'M5 11h14v10H5z M8 11V7a4 4 0 0 1 8 0v4 M12 15v2',
    sistema:'M4 7h9 M17 7h3 M4 17h3 M11 17h9 M15 5v4 M9 15v4',
    atualizacoes:'M12 4v11 M7 10l5 5 5-5 M4 20h16'
  };
  // Pages of the top bar and the sections each one holds, in sub-nav order.
  const PAGES={
    "sec-inicio":["sec-inicio"],
    "sec-contas":["sec-contas"],
    "sec-notificacoes":["sec-notificacoes","sec-diagnostico"],
    "sec-aparencia":["sec-aparencia"],
    "sec-seguranca":["sec-seguranca"],
    "sec-sistema":["sec-sistema","sec-rede","sec-atalhos","sec-atualizacoes","sec-relatorio"]
  };
  const HOME="sec-inicio", SEARCH="search-results";
  const pageOf=id=>Object.keys(PAGES).find(page=>PAGES[page].includes(id));
  let currentSection=HOME;
  function display(id){
    const page=pageOf(id);
    for(const group of document.querySelectorAll('.prefs>.group'))group.hidden=group.id!==id;
    for(const sub of document.querySelectorAll('.sub-nav'))sub.hidden=sub.dataset.page!==page;
    const mark=(link,on)=>on?link.setAttribute('aria-current','page'):link.removeAttribute('aria-current');
    for(const link of document.querySelectorAll('.settings-nav a'))mark(link,link.hash==='#'+page);
    for(const link of document.querySelectorAll('.sub-nav a'))mark(link,link.hash==='#'+id);
    document.querySelector('.prefs').scrollTop=0;
  }
  function showSection(id){
    currentSection=pageOf(id)?id:HOME;
    display(currentSection);
    history.replaceState(null,'','#'+currentSection);
    window.dispatchEvent(new Event("zeph:section"));
  }
  // Search (search.js) borrows the page area and gives it back.
  window.ZephNav={show:showSection,current:()=>currentSection,search:on=>display(on?SEARCH:currentSection)};
  for(const el of document.querySelectorAll('[data-icon]')){
    const svg=document.createElementNS('http://www.w3.org/2000/svg','svg'),path=document.createElementNS('http://www.w3.org/2000/svg','path');
    svg.setAttribute('viewBox','0 0 24 24');svg.setAttribute('aria-hidden','true');path.setAttribute('d',paths[el.dataset.icon]);svg.appendChild(path);el.prepend(svg);
  }
  for(const link of document.querySelectorAll('a[href^="#sec-"]'))link.onclick=e=>{e.preventDefault();showSection(link.hash.slice(1));};
  showSection(location.hash.slice(1));
  diagnostics();timer=setInterval(diagnostics,3000);window.addEventListener("pagehide",()=>clearInterval(timer));
})();
