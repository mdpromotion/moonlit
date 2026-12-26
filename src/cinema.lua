local assdraw = require 'mp.assdraw'
local opt = {embedded=0, aid=-1, sid=-1, ru=0, mode='balanced', adaptive=1, stats=0, speed=1, zoom=0}
require('mp.options').read_options(opt, 'cinema')
local function tr(en,ru) return opt.ru == 1 and ru or en end
local kind = {aid='audio', sid='sub'}
local names = {aid=tr('Audio','Озвучка'), sid=tr('Subtitles','Субтитры')}
local langs = {ru=tr('Russian','Русский'),rus=tr('Russian','Русский'),en='English',eng='English',uk=tr('Ukrainian','Українська'),ukr=tr('Ukrainian','Українська')}
local standalone = os.getenv('CINEMA_STANDALONE') == '1'
local active, last, pending = false, nil, {}

local function emit(key, value)
    local line='PC:' .. key .. ':' .. tostring(value)
    if opt.embedded==1 then mp.commandv('script-message','moonlit-event',line)
    else mp.msg.info(line) end
end
local track_cache
local function tracks(key)
    if not track_cache then
        track_cache={aid={},sid={}}
        for _,t in ipairs(mp.get_property_native('track-list',{})) do
            local list=t.type=='audio' and track_cache.aid or t.type=='sub' and track_cache.sid
            if list and t['ff-index'] then list[#list+1]=t end
        end
    end
    return track_cache[key] or {}
end
mp.observe_property('track-list','native',function() track_cache=nil end)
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
local schedule
local function wake()
    until_time=mp.get_time()+0.9
    if schedule then schedule() end
end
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
    track_cache=nil
    for key,index in pairs({aid=opt.aid,sid=opt.sid}) do
        local id = 'no'
        if index >= 0 then
            pending[key] = true
            for _,t in ipairs(tracks(key)) do
                if t['ff-index'] == index then id=tostring(t.id); pending[key]=nil; break end
            end
        elseif index == -2 then pending[key]=true end
        if standalone and pending[key] then
            -- Let mpv choose a local fallback without replacing the series preference.
            pending[key]=nil
        else
            mp.set_property(key,id)
        end
    end
    active=true
    emit('ready',1)
    mp.add_timeout(0.35,function() emit('focus',1) end)
    mp.observe_property('aid','native',function() remember('aid') end)
    mp.observe_property('sid','native',function() remember('sid') end)
    resume()
end)
if opt.embedded==0 then
    local saved_at
    mp.observe_property('time-pos','number',function(_,v)
        if active and v then
            local now=mp.get_time()
            if not saved_at or now-saved_at>=5 then emit('pos',v);saved_at=now end
            last=v
        end
    end)
end
mp.register_event('end-file',function(e)
    if opt.embedded==1 then active=false;return end
    if e.reason=='eof' then emit('done',1)
    elseif last then emit('pos',last) end
    active=false
end)

-- Standalone windows use mpv's own controls and keyboard shortcuts.
if standalone then return end

-- Efficiency keeps mpv's normal image processing.
if opt.mode=='quality' then
    local quality={scale='ewa_lanczossharp',cscale='spline36',dscale='mitchell',
        ['linear-downscaling']='yes',['correct-downscaling']='yes',
        ['sigmoid-upscaling']='yes',['dither-depth']='auto',deband='yes'}
    for key,value in pairs(quality) do
        local ok,err=mp.set_property('options/'..key,value)
        if not ok then mp.msg.warn(key,err) end
    end
end
mp.set_property_number('speed',opt.speed)
mp.set_property_number('video-zoom',opt.zoom)

local stats=mp.create_osd_overlay('ass-events')
local function update_stats()
    if not active then return end
    local passes=mp.get_property_native('vo-passes',{}).fresh or {}
    local ns=0
    for _,pass in ipairs(passes) do ns=ns+(pass.avg or 0) end
    local get=mp.get_property
    local decoder=get('hwdec-current','no')
    local cache=mp.get_property_native('demuxer-cache-state',{})
    local copy=decoder=='d3d11va' and get('options/d3d11va-zero-copy','?') or '—'
    local lines={
        'Moonlit   /   '..opt.mode:upper()..'     Ctrl+I',
        get('width','?')..'×'..get('height','?')..'   '..get('video-format','?')..string.format('   %.2f fps',mp.get_property_number('container-fps',0)),
        tr('Decoder','Декодер')..'   '..(decoder=='no' and 'CPU' or decoder),
        tr('Renderer','Рендерер')..'   '..get('current-vo','?')..'   /   swapchain '..get('options/swapchain-depth','?'),
        tr('D3D11 zero-copy setting','Настройка D3D11 zero-copy')..'   '..copy,
        tr('Buffer','Буфер')..'   '..string.format('%.1f MiB   /   %.1f s',(cache['total-bytes'] or 0)/1048576,cache['cache-duration'] or 0),
        tr('GPU passes','Проходы GPU')..'   '..(ns>0 and string.format('%.3f ms',ns/1e6) or '—'),
        tr('Dropped (VO / decoder)','Пропуски (вывод / декодер)')..'   '..get('frame-drop-count','0')..' / '..get('decoder-frame-drop-count','0')
    }
    stats.res_y=720
    stats.data='{\\an7\\pos(16,60)\\fnSegoe UI Semibold\\fs17\\bord2\\shad0\\1c&HFFFFFF&\\3c&H101010&}'..table.concat(lines,'\\N')
    stats:update()
end
local stats_timer=mp.add_periodic_timer(1,update_stats)
if opt.stats==0 then stats_timer:kill() end
local function change(key,value)
    if opt[key]==value then return end
    opt[key]=value
    if key=='stats' then
        if value==1 then update_stats();stats_timer:resume()
        else stats_timer:kill();stats:remove() end
    elseif key=='speed' or key=='zoom' then
        mp.set_property_number(key=='zoom' and 'video-zoom' or key,value)
    end
    emit('option',key..'='..value)
    wake()
end
local function toggle_stats() change('stats',1-opt.stats) end
mp.add_forced_key_binding('Ctrl+i','cinema-stats',toggle_stats)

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
local feedback
local function pause()
    if next(pending) then return end
    mp.commandv('cycle','pause')
    feedback={start=mp.get_time(),symbol=mp.get_property_native('pause') and 'pause' or 'play'}
    wake()
end
local function skip(delta,absolute)
    local now=mp.get_time()
    local pos=mp.get_property_number('time-pos',0)
    local dur=mp.get_property_number('duration')
    local target=math.max(0,pos+delta)
    if dur and dur>0 then target=math.min(target,dur) end
    local amount=target-pos
    if not absolute and feedback and feedback.seconds and feedback.seconds*delta>0
        and now-feedback.start<0.7 then
        amount=amount+feedback.seconds
    end
    feedback=math.abs(amount)>=0.5 and {start=now,seconds=amount} or nil
    if absolute then mp.commandv('seek',target,'absolute+exact')
    else mp.commandv('seek',delta,'relative+exact') end
    wake()
end
local fullscreen=true
local function toggle()
    fullscreen=not fullscreen
    emit('toggle',1)
    wake()
end
local function control(cmd)
    if cmd=='maximize' then fullscreen=false end
    emit('chrome-'..cmd,1)
end
local volume_until=0
local function volume(d)
    volume_until=mp.get_time()+0.9
    mp.commandv('add','volume',d)
    mp.set_property_native('mute',false)
    wake()
end
local function move(d)
    if panel=='aid' or panel=='sid' then cursor=math.max(0,math.min(#tracks(panel),cursor+d))
    else volume(-d*5) end
end
local function dismiss()
    if panel and not pending[panel] then panel=nil else fullscreen=false; emit('window',1) end
    wake()
end
local accent,white,dim,base,chip='4830FF','FFFFFF','DEDEDE','101010','383838'
local fade={button=0x70,panel=0x30,tooltip=0x24}
-- Segoe MDL2 glyphs shipped with Windows 10 and 11.
local glyphs={
    minimize='',maximize='',restore='',close='',
    back='',play='',pause='',mute='',volume='',
    audio='',subs='',settings='',fullscreen=''
}
local function edge_at(x,y,w,h)
    if fullscreen then return '' end
    return (y<6 and 'n' or y>=h-6 and 's' or '')..(x<6 and 'w' or x>=w-6 and 'e' or '')
end
local utils=require 'mp.utils'
local prefix=utils.join_path(os.getenv('TEMP') or '.', 'cinema-'..mp.get_property('pid')..'-')
local thumb={}
local function request(key)
    if thumb.wanted==key then return end
    if opt.embedded==1 then
        thumb.wanted=key
        emit('seek-preview',key)
        return
    end
    local file=io.open(prefix..'request','w')
    if file then file:write(key);file:close();thumb.wanted=key end
end
local function clear_preview()
    if thumb.shown then mp.commandv('overlay-remove',42);thumb.shown=nil end
    thumb.frame=nil
    if thumb.job then request('-') end
end
local function cleanup()
    for _,suffix in ipairs({'request','ready','0.bgra','1.bgra'}) do os.remove(prefix..suffix) end
end
local function stop_preview()
    if opt.embedded==1 then emit('preview-stop',1)
    else mp.abort_async_command(thumb.job) end
end
local function preview_closed(status)
    if status=='failed' then thumb.retry=mp.get_time()+2 end
    thumb.job,thumb.stopping=nil,nil
    clear_preview()
end
mp.register_script_message('moonlit-preview-closed',preview_closed)
mp.register_event('shutdown',function()
    clear_preview()
    if thumb.job and opt.embedded==0 then stop_preview() end
    cleanup()
end)

local function start_preview(key,scale)
    local width=math.max(128,math.min(480,math.floor(192*scale/16)*16))
    local height=width*9/16
    if thumb.job and thumb.width~=width and not thumb.stopping then
        thumb.stopping=true
        stop_preview()
    end
    if not thumb.job and mp.get_time()>=(thumb.retry or 0) then
        cleanup()
        thumb.wanted,thumb.frame=nil,nil
        local size=width..':'..height
        local filter='lavfi=[scale='..size..':force_original_aspect_ratio=decrease,pad='..size..':(ow-iw)/2:(oh-ih)/2,format=bgra]'
        thumb.width,thumb.height=width,height
        if opt.embedded==1 then
            thumb.job=true
            emit('preview',width)
            request(key)
            return
        end
        request(key)
        thumb.job=mp.command_native_async({
            name='subprocess',playback_only=true,
            args={os.getenv('CINEMA_MPV') or 'mpv.exe','--no-config','--no-ytdl','--pause',
                '--no-audio','--no-sub','--no-sub-auto','--no-osc','--no-input-terminal','--vo=null',
                '--vd-lavc-threads=2','--demuxer-max-bytes=8MiB','--vf='..filter,'--really-quiet',
                '--script='..os.getenv('CINEMA_PREVIEW'),'--script-opts=preview-parent='..mp.get_property('pid')..',preview-idle='..(opt.mode=='efficiency' and '2' or '8'),
                '--',mp.get_property('path')}
        },function(ok,result)
            if not thumb.stopping and (not ok or result.status~=0) then thumb.retry=mp.get_time()+2 end
            preview_closed()
        end)
    end
end
local function accept_frame(line)
    local time,slot=line:match('^(%d+):([01]):[01]$')
    if time and time==thumb.wanted and thumb.job and not thumb.stopping then
        thumb.frame,thumb.slot=line,slot
        if opt.embedded==1 and schedule then schedule() end
    end
end
mp.register_script_message('moonlit-frame',accept_frame)
local function preview(second,cx,bottom,scale)
    local key=tostring(second)
    start_preview(key,scale)
    if not thumb.job or thumb.stopping then return end
    request(key)
    local width,height=thumb.width,thumb.height
    if opt.embedded==0 then
        local info=io.open(prefix..'ready','r')
        if info then accept_frame(info:read('*l') or '');info:close() end
    end
    if not thumb.frame then return end
    local py=math.floor(bottom*scale-height)
    if thumb.shown~=thumb.frame or thumb.y~=py then
        thumb.x,thumb.y=math.floor(cx*scale-width/2),py
        mp.commandv('overlay-add',42,thumb.x,py,prefix..thumb.slot..'.bgra',0,'bgra',width,height,width*4)
        thumb.shown=thumb.frame
    end
    return width/scale,height/scale,thumb.x/scale
end

local adjusting,slider
local motion={}
local animating=false
local last_draw,dt=0,0
local function animate(name,on)
    local value=motion[name] or 0
    value=math.max(0,math.min(1,value+dt*(on and 6.5 or -7.5)))
    motion[name]=value
    if value>0 and value<1 then animating=true end
    return value*value*(3-2*value)
end

local moving
local single_click
local function cancel_click()
    if single_click then single_click:kill();single_click=nil end
end
local function draw()
    animating=false
    hover=nil
    if not active then return end
    local paused=mp.get_property_native('pause')
    local now=mp.get_time()
    dt,last_draw=math.min(0.04,now-last_draw),now
    local visible=panel or drag or adjusting or now<=(until_time or 0)
    local opacity=animate('controls',visible)
    if not visible and opacity==0 then
        clear_preview()
        motion={}
        if layer.data~='' then layer:remove();layer.data='' end
        return
    end
    local w,h=mp.get_osd_size()
    if not w or w<1 or h<1 then return end
    local W=math.max(780,math.min(w,1680))
    local H=math.floor(h*W/w)
    local mx,my=mp.get_mouse_pos()
    mx,my=mx*W/w,my*W/w
    local a=assdraw.ass_new()
    local function faded(alpha)
        return 255-math.floor((255-(alpha or 0))*opacity+0.5)
    end
    local function box(x,y,width,height,r,color,alpha)
        if width<=0 then return end
        a:new_event();a:pos(0,0);a:an(7)
        a:append(string.format('{\\bord0\\shad0\\1c&H%s&\\1a&H%02X&}',color,faded(alpha)))
        a:draw_start();a:round_rect_cw(x,y,x+width,y+height,math.min(r,width/2,height/2));a:draw_stop()
    end
    local function text(x,y,s,size,col,align,font,alpha)
        a:new_event();a:pos(x,y);a:an(align or 4)
        a:append(string.format('{\\fn%s\\fs%d\\bord0\\shad0\\q2\\1c&H%s&}',font or 'Segoe UI Semibold',size,col or white))
        if alpha or opacity<1 then a:append(string.format('{\\1a&H%02X&}',faded(alpha))) end
        a:append(mp.command_native({'escape-ass',tostring(s)}))
    end
    local function hit(x,y,width,height,fn)
        if mx>=x and mx<=x+width and my>=y and my<=y+height then hover=fn; return true end
        return false
    end
    local function button(x,y,width,s,fn,primary)
        local over=hit(x,y,width,36,fn)
        box(x,y,width,36,7,primary and (over and 'FFDC80' or accent) or (over and '505050' or chip))
        text(x+width/2,y+18,s,19,primary and base or white,5)
    end
    -- One coordinate system for the ASS surface and mouse hit testing.
    local x=16
    local right=W-x
    local y=H-48+math.floor(6*(1-opacity))
    local line=y-11
    local pos,dur=mp.get_property_number('time-pos',0),mp.get_property_number('duration',0)
    local hint
    local function triangle(cx,cy,width,height,alpha)
        local tail=cx-width/2
        a:new_event();a:pos(0,0);a:an(7)
        a:append(string.format('{\\bord0\\shad0\\1c&HFFFFFF&\\1a&H%02X&}',faded(alpha)))
        a:draw_start()
        a:move_to(tail,cy-height/2);a:line_to(cx+width/2,cy);a:line_to(tail,cy+height/2)
        a:draw_stop()
    end
    local function playback_icon(cx,cy,glyph,size,alpha)
        if glyph==glyphs.play then
            triangle(cx+size/12,cy,size*0.86,size,alpha)
        else
            for _,offset in ipairs({-0.38,0.12}) do
                box(cx+size*offset,cy-size/2,size*0.26,size,1,white,alpha)
            end
        end
    end
    local function icon(bx,by,glyph,label,fn,on)
        local over=hit(bx,by,38,38,fn)
        local glow=animate('icon'..bx..(by<50 and 'top' or 'bottom'),over)
        if glow>0 then
            local r=14+3*glow
            box(bx+19-r,by+19-r,2*r,2*r,r,glyph==glyphs.close and '4635CE' or 'FFFFFF',255-math.floor(68*glow))
        end
        if over then
            hint={x=bx+19,y=by<50 and by+58 or by-36,label=label}
        end
        if on then box(bx+11,by+31,16,2,1,accent) end
        if glyph==glyphs.play or glyph==glyphs.pause then
            playback_icon(bx+19,by+19,glyph,16)
        else
            text(bx+19,by+19,glyph,by<50 and 15 or 18,white,5,'Segoe MDL2 Assets')
        end
    end
    hit(x+44,6,right-x-164,50,function()
        if not fullscreen then moving={x=mx,y=my} end
    end)
    box(right-114,12,114,38,19,base,fade.button)
    icon(right-114,12,glyphs.minimize,tr('Minimize','Свернуть'),function() control('minimize') end)
    icon(right-76,12,fullscreen and glyphs.restore or glyphs.maximize,
        fullscreen and tr('Windowed','В окно') or tr('Maximize / restore','Развернуть / восстановить'),
        function() control('maximize') end)
    icon(right-38,12,glyphs.close,tr('Close','Закрыть'),function() control('close') end)
    box(x,12,38,38,19,base,fade.button)
    icon(x,12,glyphs.back,tr('Library','Медиатека'),function() mp.commandv('quit') end)
    local title=mp.get_property('media-title','Moonlit')
    local function chars(str)
        local _,n=str:gsub('[^\128-\191]','')
        return n
    end
    local function shorten(str,limit)
        if chars(str)<=limit then return str end
        local n=0
        for i in str:gmatch('()[^\128-\191]') do
            n=n+1
            if n>limit then return str:sub(1,i-1)..'…' end
        end
    end
    title=shorten(title,math.min(60,math.floor((W-240)/10)))
    local function pill(bx,by,label,size)
        local width=chars(label)*(by==y and 6.5 or 8)+24
        box(bx,by,width,38,19,base,fade.button)
        text(bx+width/2,by+19,label,size,white,5)
    end
    pill(x+46,12,title,17)
    local left,finish=x,right
    local length=finish-left
    local fraction=math.min(1,math.max(0,(mx-left)/length))
    local function jump()
        if dur>0 then skip(dur*fraction-pos,true) end
    end
    seek=jump
    local onbar=hit(left-6,line-9,length+12,18,jump)
    local progress=drag and fraction or math.min(1,pos/math.max(1,dur))
    local zoom=animate('timeline',onbar or drag)
    local thickness=4+2*zoom
    box(left,line-thickness/2,length,thickness,3,base,0xA0)
    box(left,line-thickness/2,length,thickness,3,white,0xB0)
    box(left,line-thickness/2,length*progress,thickness,3,accent)
    local r=5+2*zoom
    box(left+length*progress-r,line-r,2*r,2*r,r,accent)
    if (onbar or drag) and not adjusting and not panel and dur>0 then
        wake()
        local cx=math.max(left+101,math.min(finish-101,mx))
        local bottom=line-46+math.floor(7*(1-zoom))
        local second=math.min(math.floor(dur*fraction),math.max(0,math.ceil(dur)-1))
        local pw,ph,px=preview(second,cx,bottom,w/W)
        if pw then
            box(px-3,bottom-ph-3,pw+6,ph+6,5,base,0x18)
        end
        box(cx-37,bottom+5,74,27,13,base,fade.tooltip)
        text(cx,bottom+18,clock(second),16,white,5)
    else
        clear_preview()
        if opt.mode~='efficiency' and not panel and not adjusting and math.abs(my-line)<65 and now+0.8<until_time then start_preview('-',w/W) end
    end
    local expanded=adjusting or (not drag and mx>=x+46 and mx<=x+84+((motion.volume or 0)>0 and 74 or 0)
        and my>=y and my<=y+38)
    if expanded then wake() end
    local slide=animate('volume',expanded)
    box(x,y,38,38,19,base,fade.button)
    box(x+46,y,38+74*slide,38,19,base,fade.button)
    pill(x+92+74*slide,y,clock(drag and dur*fraction or pos)..' / '..clock(dur),17)
    box(right-158,y,158,38,19,base,fade.button)
    icon(x,y,paused and glyphs.play or glyphs.pause,paused and tr('Play','Смотреть') or tr('Pause','Пауза'),pause)
    local vol=math.floor(mp.get_property_number('volume',100))
    local muted=mp.get_property_native('mute')
    icon(x+46,y,muted and glyphs.mute or glyphs.volume,muted and tr('Unmute  M','Включить звук  M') or tr('Mute  M','Без звука  M'),
        function() mp.commandv('cycle','mute') end)
    local vx=x+87
    slider=function()
        local level=math.floor(100*math.max(0,math.min(1,(mx-vx)/56))+0.5)
        mp.set_property_number('volume',level)
        mp.set_property_native('mute',level==0)
        wake()
    end
    if slide>0 then
        local len=56*slide
        local fill=len*(muted and 0 or math.min(vol/100,1))
        box(vx,y+17.5,len,3,1.5,white,0xA0)
        box(vx,y+17.5,fill,3,1.5,white)
        local hot=hit(vx-3,y,74,38,slider)
        local radius=(hot and 6 or 5)*slide
        box(vx+fill-radius,y+19-radius,2*radius,2*radius,radius,white)
        if hot or adjusting then hint={x=vx+fill,y=y-36,label=vol..'%'} end
    end
    if volume_until>mp.get_time() and not hint and not onbar then
        hint={x=x+65,y=y-36,label=vol..'%'}
    end
    local function picker(key,bx,glyph)
        local label=tr('Off','Выкл.')
        local id=mp.get_property_number(key)
        for _,t in ipairs(tracks(key)) do
            if t.id==id then label=language(t); break end
        end
        icon(bx,y,glyph,names[key]..' · '..label,function() menu(key) end,panel==key or (key=='sid' and id))
    end
    picker('aid',right-155,glyphs.audio)
    picker('sid',right-117,glyphs.subs)
    icon(right-79,y,glyphs.settings,tr('Settings','Настройки'),function() menu('settings') end,panel=='settings')
    icon(right-41,y,glyphs.fullscreen,tr('Fullscreen','Полный экран'),toggle)
    if hint and not panel and not drag then
        local width=math.max(68,chars(hint.label)*8+22)
        local center=math.max(x+width/2,math.min(right-width/2,hint.x))
        box(center-width/2,hint.y-15,width,30,7,base,fade.tooltip)
        text(center,hint.y,hint.label,15,white,5)
    end
    if feedback and not drag and not panel then
        local age=mp.get_time()-feedback.start
        local d=feedback.seconds
        local life=d and 0.85 or 0.62
        if age>=life then feedback=nil
        else
            local opacity=math.min(1,(life-age)/0.22)
            local alpha=math.floor(255*(1-opacity))
            local cx,cy=W*(d and (d<0 and 0.13 or 0.87) or 0.5),H/2
            local radius=(d and 43 or 34)+math.floor(4*math.min(age/0.18,1))
            box(cx-radius,cy-radius,2*radius,2*radius,radius,'000000',255-math.floor(153*opacity))
            if d then
                local n=math.floor(math.abs(d)+0.5)
                local dir=d<0 and -1 or 1
                for i=-1,1 do
                    triangle(cx+dir*i*13,cy-11,dir*11,18,alpha)
                end
                text(cx,cy+15,n..tr(' s',' с'),18,white,5,nil,alpha)
            else
                playback_icon(cx,cy,glyphs[feedback.symbol],26,alpha)
            end
        end
    end
    local lift=math.floor(12*(1-animate('menu',panel)))
    if panel=='settings' then
        local bx,by=right-604,y-248+lift
        box(bx,by,604,220,12,base,fade.panel)
        hit(bx,by,604,220,function() end)
        box(bx+300,by+16,1,188,0,chip)
        local col=bx+317
        text(col,by+23,tr('Rendering','Обработка видео'),20)
        local modes={quality=tr('Quality','Качество'),balanced=tr('Balanced','Баланс'),
            efficiency=tr('Efficiency','Экономия')}
        text(col,by+63,modes[opt.mode],18,accent)
        local function switch(row,label,key,fn)
            text(col,row+18,label,16)
            local on=opt[key]==1
            button(col+207,row,62,on and tr('On','Вкл.') or tr('Off','Выкл.'),fn,on)
        end
        switch(by+100,tr('Adaptive UI','Адаптивный интерфейс'),'adaptive',function() change('adaptive',1-opt.adaptive) end)
        switch(by+147,tr('Statistics    Ctrl+I','Статистика    Ctrl+I'),'stats',toggle_stats)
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
            function() change('speed',math.max(0.25,speed-0.25)) end,
            function() change('speed',1) end,
            function() change('speed',math.min(3,speed+0.25)) end)
        setting(by+88,tr('Zoom','Масштаб'),math.floor(100*2^zoom+0.5)..'%',
            function() change('zoom',math.max(-1,zoom-0.15)) end,
            function() change('zoom',0) end,
            function() change('zoom',math.min(1,zoom+0.15)) end)
        text(bx+17,by+150,tr('Source quality','Исходное качество'),16,dim)
        text(bx+283,by+150,mp.get_property('height','—')..'p',16,white,6)
        button(bx+16,by+170,267,tr('Reset window to 1344×756','Сбросить размер до 1344×756'),function()
            panel,fullscreen=nil,false
            control('reset-size')
        end)
    elseif panel then
        local key=panel
        local list=tracks(key)
        local count=math.min(#list+1,math.max(2,math.floor((H-298)/42)))
        scroll=math.min(cursor,math.max(scroll,cursor-count+1))
        local height=count*42+(pending[key] and 106 or 70)
        local width=pending[key] and 460 or 322
        for _,t in ipairs(list) do
            width=math.max(width,math.min(490,176+9*chars(language(t)..(t.title or ''))))
        end
        local bx,by=right-width,y-28-height+lift
        box(bx,by,width,height,17,base,fade.panel)
        hit(bx,by,width,height,function() end)
        text(bx+22,by+29,names[key],21,white)
        text(right-21,by+29,(cursor+1)..' / '..(#list+1)..'     ↑  ↓    Enter',16,dim,6)
        if pending[key] then text(bx+22,by+64,tr('Saved track unavailable. Choose a replacement.','Дорожка недоступна. Выберите замену.'),18,white) end
        for j=0,count-1 do
            local i=scroll+j
            local row=by+height-(count-j)*42-12
            local t=list[i]
            local checked=(t and t.id or nil)==mp.get_property_number(key)
            local over=hit(bx+10,row,width-20,40,function() choose(i) end)
            if over or cursor==i then box(bx+10,row,width-20,40,9,over and '505050' or chip) end
            local label=tr('Off','Выключить')
            if t then
                label=language(t)..'    '..(t.title or '')..(t.forced and '  Forced' or '')..(t['hearing-impaired'] and '  SDH' or '')
                text(right-24,row+20,(t.codec or ''):upper()..(t['demux-channel-count'] and '  '..t['demux-channel-count']..'ch' or ''),15,dim,6)
            end
            if checked then text(bx+25,row+20,'✓',19,accent) end
            text(bx+55,row+20,shorten(label,math.floor((width-150)/9)),18,checked and white or dim)
        end
    end
    if layer.data~=a.text or layer.res_x~=W or layer.res_y~=H then
        layer.res_x,layer.res_y,layer.data=W,H,a.text
        layer:update()
    end
end
-- After fade-out, only input wakes the controls. Stats have their own timer.
local timer
local function tick()
    timer=nil
    draw()
    if not active then return end
    local fast=opt.adaptive==0 or animating or feedback or drag or adjusting or (opt.embedded==0 and thumb.shown)
    if fast or panel or (until_time or 0)>mp.get_time() or (motion.controls or 0)>0 then
        schedule(fast and 1/60 or 0.1)
    end
end
schedule=function(delay)
    if timer then timer:kill() end
    timer=mp.add_timeout(delay or math.max(0,1/60-(mp.get_time()-last_draw)),tick)
end
mp.observe_property('osd-dimensions','native',function()
    if active and (panel or layer.data~='') then schedule() end
end)
mp.add_forced_key_binding('mouse_move','show',function()
    wake()
    if moving then
        local mx,my=mp.get_mouse_pos()
        local w=mp.get_osd_size()
        local scale=math.max(780,math.min(w,1680))/math.max(1,w)
        if math.abs(mx*scale-moving.x)+math.abs(my*scale-moving.y)>=4 then
            moving=nil
            cancel_click()
            control('move')
        end
    end
    if adjusting then draw();slider() end
end)
local click_delay=mp.get_property_number('options/input-doubleclick-time',250)/1000
local last_double=-1
mp.add_forced_key_binding('Ctrl+MBTN_LEFT','pin',function(e)
    if e.event~='down' and e.event~='press' then return end
    cancel_click()
    control('pin')
end,{complex=true})
mp.add_forced_key_binding('Ctrl+MBTN_LEFT_DBL','pin-double',function() end)
local function double_click()
    cancel_click()
    moving=nil
    if panel or drag or adjusting then return end
    local w,h=mp.get_osd_size()
    local mx,my=mp.get_mouse_pos()
    local scale=math.max(780,math.min(w,1680))/math.max(1,w)
    if my*scale<=56 then
        if mx*scale>56 and mx*scale<(w*scale-132) then control('maximize') end
    elseif (h-my)*scale>70 and mp.get_time()-last_double>0.1 then
        last_double=mp.get_time()
        toggle()
    end
end
mp.add_forced_key_binding('MBTN_LEFT','click',function(e)
    if e.event=='up' then
        if moving and moving.pause_on_release then pause() end
        moving=nil
        if adjusting then draw();slider();adjusting=false end
        if drag then draw();seek();drag=false end
        return
    end
    if e.event~='down' and e.event~='press' then return end
    local mx,my=mp.get_mouse_pos()
    local w,h=mp.get_osd_size()
    local edge=edge_at(mx,my,w,h)
    if edge~='' then control(edge);return end
    wake();draw()
    if hover then
        adjusting=hover==slider and e.event=='down'
        drag=hover==seek and e.event=='down'
        if not drag then hover() end
    elseif panel then dismiss()
    elseif single_click then double_click()
    elseif mp.get_time()-last_double>0.1 then
        if not fullscreen and e.event=='down' then
            local scale=math.max(780,math.min(w,1680))/math.max(1,w)
            moving={x=mx*scale,y=my*scale,video=true}
        end
        single_click=mp.add_timeout(click_delay,function()
            single_click=nil
            if moving and moving.video then moving.pause_on_release=true else pause() end
        end)
    end
end,{complex=true})
local bindings={
    a=function() menu('aid') end,s=function() menu('sid') end,
    m=function() mp.commandv('cycle','mute') end,
    f=toggle,MBTN_LEFT_DBL=double_click,ESC=dismiss,SPACE=pause,
    UP=function() move(-1) end,DOWN=function() move(1) end,
    WHEEL_UP=function() move(-1) end,WHEEL_DOWN=function() move(1) end,
    ENTER=function() if panel then choose(cursor) else toggle() end end,
    LEFT=function() skip(-5) end,
    RIGHT=function() skip(5) end,
}
for key,fn in pairs(bindings) do
    local arrow=key=='UP' or key=='DOWN' or key=='LEFT' or key=='RIGHT'
    mp.add_forced_key_binding(key,'cinema-'..key,function() wake();fn() end,{repeatable=arrow})
end
