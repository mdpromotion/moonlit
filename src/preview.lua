-- A paused decoder keeps the demuxer and seek index open across hover requests.
local opt={parent='',idle=8}
require('mp.options').read_options(opt,'preview')
local utils=require 'mp.utils'
local prefix=utils.join_path(os.getenv('TEMP') or '.', 'cinema-'..opt.parent..'-')
local current,exact,busy,started,slot=nil,false,true,mp.get_time(),0
local cache,order={},{}
local function publish(key,data)
    slot=1-slot
    local out=io.open(prefix..slot..'.bgra','wb')
    if not out then return end
    local ok=out:write(data)
    out:close()
    if not ok then return end
    local info=io.open(prefix..'ready','w')
    if info then info:write(key,':',slot,':',exact and '1' or '0');info:close() end
end
mp.register_event('playback-restart',function()
    busy=false
    if not current then return end
    local frame=mp.command_native({'screenshot-raw','video','bgra'})
    if not frame or frame.format~='bgra' then return end
    if exact then
        if not cache[current] then order[#order+1]=current end
        cache[current]=frame.data
        if #order>math.min(48,math.floor(8*1024*1024/#frame.data)) then cache[table.remove(order,1)]=nil end
    end
    publish(current,frame.data)
end)
local idle=mp.get_time()
mp.add_periodic_timer(0.012,function()
    local now=mp.get_time()
    -- A new pointer target can interrupt an expensive frame-accurate seek.
    if busy and not exact and now-started<2 then return end
    local input=io.open(prefix..'request','r')
    if not input then mp.commandv('quit');return end
    local key=input:read('*l')
    input:close()
    if not key or not key:match('^%d+$') then
        if now-idle>opt.idle then mp.commandv('quit') end
        return
    end
    idle=now
    if busy and cache[key] then return end
    if key~=current then
        current,exact=key,cache[key]~=nil
        if exact then publish(key,cache[key]);return end
    elseif not busy and not exact and now-started>0.09 then
        exact=true
    else return end
    busy,started=true,now
    mp.commandv('seek',key,exact and 'absolute+exact' or 'absolute+keyframes')
end)
