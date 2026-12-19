local input = require 'mp.input'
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
local function menu(key, next_step)
    local list = tracks(key)
    local rows, selected = {tr('Off','Выключить')}, 1
    for i,t in ipairs(list) do
        rows[i+1] = table.concat({langs[t.lang] or t.lang or ('№ '..t.id),
            t.title or '', t.codec or '', t['demux-channel-count'] and t['demux-channel-count']..' ch' or '',
            t.forced and 'Forced' or '', t['hearing-impaired'] and 'SDH' or ''},'  ')
        if t.id == mp.get_property_number(key) then selected = i+1 end
    end
    input.select({
        prompt = names[key] .. (pending[key] and tr(': track unavailable. Choose a replacement',': нет совпадения. Выберите замену') or ''),
        items = rows, default_item = selected,
        submit = function(i)
            mp.set_property(key, i == 1 and 'no' or tostring(list[i-1].id))
            pending[key] = nil
            remember(key)
            if next_step then mp.add_timeout(0.1,next_step) end
        end,
    })
end
local function resume()
    for _,key in ipairs({'aid','sid'}) do
        if pending[key] then menu(key,resume); return end
    end
    mp.set_property_native('pause',false)
    mp.osd_message(tr('A  Audio     S  Subtitles     F  Fullscreen','A  Озвучка     S  Субтитры     F  Во весь экран'), 4)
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
mp.add_forced_key_binding('a','audio',function() menu('aid') end)
mp.add_forced_key_binding('s','subtitles',function() menu('sid') end)
local function toggle() emit('toggle',1) end
mp.add_forced_key_binding('f','fullscreen',toggle)
mp.add_forced_key_binding('MBTN_LEFT_DBL','double-click',toggle)
mp.add_forced_key_binding('ESC','window',function() emit('window',1) end)
