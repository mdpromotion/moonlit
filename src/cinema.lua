local assdraw = require 'mp.assdraw'
local opt = {aid=-1, sid=-1, ru=0}
require('mp.options').read_options(opt, 'cinema')
local function tr(en,ru) return opt.ru == 1 and ru or en end
local kind = {aid='audio', sid='sub'}
local names = {aid=tr('Audio','Озвучка'), sid=tr('Subtitles','Субтитры')}
local langs = {ru=tr('Russian','Русский'),rus=tr('Russian','Русский'),en='English',eng='English',uk='Українська'}
local active, last, pending = false, nil, {}

local function emit(key, value)
    mp.msg.info('PC:' .. key .. ':' .. tostring(value))
end
local function tracks(key)
    local list = {}
    for _, t in ipairs(mp.get_property_native('track-list')) do
        if t.type == kind[key] and t['ff-index'] then list[#list+1] = t end
    end
    return list
end
local function remember(key)
    if not active or pending[key] then return end
    local id = mp.get_property_number(key)
    for _, t in ipairs(tracks(key)) do
        if t.id == id then emit(key,t['ff-index']); return end
    end
    if not id then emit(key,-1) end
end
local layer = mp.create_osd_overlay('ass-events')
local panel, cursor, scroll, until_time, hover, seek, drag
local function wake() until_time=mp.get_time()+1.6 end
local function menu(key)
    wake()
    if panel and pending[panel] then return end
    if panel==key then panel=nil; return end
    panel,cursor,scroll=key,0,0
    for i,t in ipairs(tracks(key)) do
        if t.id==mp.get_property_number(key) then cursor=i end
    end
end
local function resume()
    for _,key in ipairs({'aid','sid'}) do
        if pending[key] then menu(key); return end
    end
    mp.set_property_native('pause',false)
    wake()
end
mp.register_event('file-loaded',function()
    if active then mp.commandv('quit'); return end
    for key,index in pairs({aid=opt.aid,sid=opt.sid}) do
        local id = 'no'
        if index >= 0 then
            pending[key] = true
            for _,t in ipairs(tracks(key)) do
                if t['ff-index'] == index then id=tostring(t.id); pending[key]=nil; break end
            end
        elseif index == -2 then pending[key]=true end
        mp.set_property(key,id)
    end
    active=true
    emit('ready',1)
    mp.add_timeout(0.35,function() emit('focus',1) end)
    mp.observe_property('aid','native',function() remember('aid') end)
    mp.observe_property('sid','native',function() remember('sid') end)
    resume()
end)
mp.observe_property('time-pos','number',function(_,v)
    if active and v then
        if not last or math.floor(last) ~= math.floor(v) then emit('pos',v) end
        last=v
    end
end)
mp.register_event('end-file',function(e)
    if e.reason=='eof' then emit('done',1)
    elseif last then emit('pos',last) end
    active=false
end)

local function choose(i)
    if panel~='aid' and panel~='sid' then return end
    local key,needed=panel,pending[panel]
    local t=tracks(key)[i]
    if i~=0 and not t then return end
    mp.set_property(key,t and tostring(t.id) or 'no')
    if key=='sid' then mp.set_property_native('sub-visibility',true) end
    pending[key],panel=nil,nil
    remember(key)
    if needed then resume() end
    wake()
end
local function clock(n)
    n=math.floor(n)
    return (n>=3600 and math.floor(n/3600)..':' or '')..string.format('%02d:%02d',math.floor(n/60)%60,n%60)
end
local function language(t)
    return langs[t.lang] or t.lang or ('#'..t.id)
end
local function selected(key)
    local id=mp.get_property_number(key)
    for _,t in ipairs(tracks(key)) do
        if t.id==id then return language(t) end
    end
    return tr('Off','Выкл.')
end
local function pause() if not next(pending) then mp.commandv('cycle','pause') end; wake() end
local function toggle() emit('toggle',1); wake() end
local function volume(d)
    mp.commandv('add','volume',d)
    mp.set_property_native('mute',false)
    wake()
end
local function move(d)
    if panel=='aid' or panel=='sid' then cursor=math.max(0,math.min(#tracks(panel),cursor+d))
    else volume(-d*5) end
end
local function dismiss()
    if panel and not pending[panel] then panel=nil else emit('window',1) end
    wake()
end
local accent,white,dim,base,chip='F0BD3D','FCF8F6','CFBFB1','1B1511','2B2119'
-- ASS alpha: 00 is opaque, FF is fully transparent.
local fade={button=0x30,title=0x4A,bar=0x28,panel=0x1C,tooltip=0x1C}
local function draw()
    hover=nil
    if not active then return end
    local paused=mp.get_property_native('pause')
    if not paused and not panel and not drag and mp.get_time()>(until_time or 0) then
        if layer.data~='' then layer:remove();layer.data='' end
        return
    end
    local w,h=mp.get_osd_size()
    if not w or w<1 or h<1 then return end
    local W=math.max(1000,math.min(w,1440))
    local H=math.floor(h*W/w)
    local mx,my=mp.get_mouse_pos()
    mx,my=mx*W/w,my*W/w
    local a=assdraw.ass_new()
    local function box(x,y,width,height,r,color,alpha)
        if width<=0 then return end
        a:new_event();a:pos(0,0);a:an(7)
        a:append(string.format('{\\bord0\\shad0\\1c&H%s&\\1a&H%02X&}',color,alpha or 0))
        a:draw_start();a:round_rect_cw(x,y,x+width,y+height,math.min(r,width/2,height/2));a:draw_stop()
    end
    local function text(x,y,s,size,col,align,font)
        a:new_event();a:pos(x,y);a:an(align or 4)
        a:append(string.format('{\\fn%s\\fs%d\\bord0\\shad0\\q2\\1c&H%s&}',font or 'Segoe UI Semibold',size,col or white))
        a:append(mp.command_native({'escape-ass',tostring(s)}))
    end
    local function hit(x,y,width,height,fn)
        if mx>=x and mx<=x+width and my>=y and my<=y+height then hover=fn; return true end
        return false
    end
    local function button(x,y,width,s,fn,primary)
        local over=hit(x,y,width,44,fn)
        box(x,y,width,36,7,primary and (over and 'FFDC80' or accent) or (over and '514436' or chip))
        text(x+width/2,y+18,s,19,primary and base or white,5)
    end
    -- One coordinate system for the ASS surface and mouse hit testing.
    local x=10
    local right=W-x
    local bottom=H-10
    local y=bottom-42
    local pos,dur=mp.get_property_number('time-pos',0),mp.get_property_number('duration',0)
    local function back() mp.commandv('quit') end
    box(x,22,148,46,13,base,fade.button)
    local over=hit(x,22,148,46,back)
    text(x+74,45,tr('‹   Library','‹   Медиатека'),20,over and white or accent,5)
    local title=mp.get_property('media-title','Promotion Cinema')
    if #title<74 then
        local width=math.min(W-2*x-175,math.max(215,#title*10+40))
        box(x+160,22,width,46,13,base,fade.title)
        text(x+160+width/2,45,title,18,white,5)
    end
    if paused and not next(pending) then
        local bx,by=W/2-49,H/2-34
        box(bx,by,98,68,10,accent)
        text(W/2,H/2,'▶',34,white,5)
        hit(bx,by,98,68,pause)
    end
    box(x,bottom-48,right-x,48,9,base,fade.bar)
    local left,finish=x+71,right-490
    local length=finish-left
    local fraction=math.min(1,math.max(0,(mx-left)/length))
    local function jump()
        if dur>0 then mp.commandv('seek',dur*fraction,'absolute+exact') end
    end
    seek=jump
    local line=y+18
    local onbar=hit(left-6,line-14,length+12,28,jump)
    local progress=drag and fraction or math.min(1,pos/math.max(1,dur))
    text(right-476,line,clock(pos)..' / '..clock(dur),16,white)
    box(left,line-3,length,6,3,'54483D')
    box(left,line-3,length*progress,6,3,accent)
    box(left+length*progress-5,line-5,10,10,5,accent)
    if onbar or drag then
        box(mx-47,line-62,94,34,9,base,fade.tooltip)
        text(mx,line-45,clock(dur*fraction),17,accent,5)
    end
    button(x+6,y,54,paused and '▶' or '❚❚',pause,true)
    local vol=math.floor(mp.get_property_number('volume',100))
    button(right-337,y,68,mp.get_property_native('mute') and tr('Muted','Тихо') or vol..'%',function() mp.commandv('cycle','mute') end)
    local function picker(key,bx,width)
        local over=hit(bx,y,width,36,function() menu(key) end)
        box(bx,y,width,36,7,(over or panel==key) and '514436' or chip)
        text(bx+9,y+18,key=='sid' and 'CC' or names[key],18,white)
        text(bx+width-8,y+18,selected(key),15,accent,6)
        if key=='sid' and mp.get_property_number('sid') then box(bx+8,y+30,22,2,1,accent) end
    end
    picker('aid',right-264,111)
    picker('sid',right-148,94)
    button(right-49,y,43,'⛶',toggle)
    button(right-387,y,45,'⚙',function() menu('settings') end)
    if panel=='settings' then
        local bx,by=right-305,y-184
        box(bx,by,299,176,12,base,fade.panel)
        hit(bx,by,299,176,function() end)
        text(bx+17,by+23,tr('Playback settings','Настройки плеера'),20)
        local speed=mp.get_property_number('speed',1)
        local zoom=mp.get_property_number('video-zoom',0)
        local function setting(row,label,value,down,reset,up)
            text(bx+17,row+18,label,16)
            button(bx+139,row,36,'−',down)
            button(bx+180,row,62,value,reset)
            button(bx+247,row,36,'+',up)
        end
        setting(by+47,tr('Speed','Скорость'),string.format('%g×',speed),
            function() mp.set_property_number('speed',math.max(0.25,speed-0.25)) end,
            function() mp.set_property_number('speed',1) end,
            function() mp.set_property_number('speed',math.min(3,speed+0.25)) end)
        setting(by+88,tr('Zoom','Масштаб'),math.floor(100*2^zoom+0.5)..'%',
            function() mp.set_property_number('video-zoom',math.max(-1,zoom-0.15)) end,
            function() mp.set_property_number('video-zoom',0) end,
            function() mp.set_property_number('video-zoom',math.min(1,zoom+0.15)) end)
        text(bx+17,by+150,tr('Source quality','Исходное качество'),16,dim)
        text(bx+283,by+150,mp.get_property('height','—')..'p',16,accent,6)
    elseif panel then
        local key=panel
        local list=tracks(key)
        local count=math.min(#list+1,math.max(2,math.floor((H-298)/42)))
        scroll=math.min(cursor,math.max(scroll,cursor-count+1))
        local height=count*42+(pending[key] and 106 or 70)
        local bx,by=right-490,y-11-height
        box(bx,by,490,height,17,base,fade.panel)
        hit(bx,by,490,height,function() end)
        text(bx+22,by+29,names[key],24,white)
        text(right-21,by+29,(cursor+1)..' / '..(#list+1)..'     ↑  ↓    Enter',16,dim,6)
        if pending[key] then text(bx+22,by+64,tr('Saved track unavailable. Choose a replacement.','Дорожка недоступна. Выберите замену.'),18,accent) end
        for j=0,count-1 do
            local i=scroll+j
            local row=by+height-(count-j)*42-12
            local t=list[i]
            local checked=(t and t.id or nil)==mp.get_property_number(key)
            local over=hit(bx+10,row,470,40,function() choose(i) end)
            if over or cursor==i then box(bx+10,row,470,40,9,over and '514436' or chip) end
            local label=tr('Off','Выключить')
            if t then
                label=language(t)..'    '..(t.title or '')..(t.forced and '  Forced' or '')..(t['hearing-impaired'] and '  SDH' or '')
                text(right-24,row+20,(t.codec or ''):upper()..(t['demux-channel-count'] and '  '..t['demux-channel-count']..'ch' or ''),15,dim,6)
            end
            if checked then text(bx+25,row+20,'✓',19,accent) end
            text(bx+55,row+20,label,18,checked and accent or white)
        end
    end
    if layer.data~=a.text or layer.res_x~=W or layer.res_y~=H then
        layer.res_x,layer.res_y,layer.data=W,H,a.text
        layer:update()
    end
end
mp.add_periodic_timer(1/24,draw)
mp.add_forced_key_binding('mouse_move','show',function()
    wake()
    if drag then draw() end
end)
mp.add_forced_key_binding('MBTN_LEFT','click',function(e)
    if e.event=='up' then if drag then draw();seek();drag=false end;return end
    if e.event~='down' and e.event~='press' then return end
    draw();wake()
    if hover then
        drag=hover==seek and e.event=='down'
        if not drag then hover() end
    elseif panel then dismiss()
    else pause() end
end,{complex=true})
local bindings={
    a=function() menu('aid') end,s=function() menu('sid') end,
    f=toggle,MBTN_LEFT_DBL=toggle,ESC=dismiss,SPACE=pause,
    UP=function() move(-1) end,DOWN=function() move(1) end,
    WHEEL_UP=function() move(-1) end,WHEEL_DOWN=function() move(1) end,
    ENTER=function() if panel then choose(cursor) else toggle() end end,
    LEFT=function() mp.commandv('seek',-5,'relative+exact') end,
    RIGHT=function() mp.commandv('seek',5,'relative+exact') end,
}
for key,fn in pairs(bindings) do
    mp.add_forced_key_binding(key,'cinema-'..key,function() wake();fn() end,{repeatable=key=='UP' or key=='DOWN'})
end
