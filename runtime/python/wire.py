"""Strict canonical runtime-v1 Protobuf subset; no executable serialization."""
import struct
MAX_FRAME=65536
REQUEST={1:'int',2:'str',3:'str',4:'str',5:'int',6:'int',7:'int',8:'int',9:'str',15:'bytes',17:'str'}
EVENT={1:'int',2:'str',3:'int',4:'int',5:'str',6:'str',7:'int',8:'int',9:'int',11:'bytes'}
def varint(value):
    if not isinstance(value,int) or not 0<=value<2**64:raise ValueError('invalid integer')
    out=bytearray()
    while value>127:out.append((value&127)|128);value>>=7
    out.append(value);return bytes(out)
def number(data,offset):
    value=0;start=offset
    for shift in range(0,70,7):
        if offset>=len(data):raise ValueError('truncated integer')
        byte=data[offset];offset+=1;value|=(byte&127)<<shift
        if byte<128:
            if varint(value)!=data[start:offset]:raise ValueError('noncanonical integer')
            return value,offset
    raise ValueError('oversized integer')
def encode(value,schema):
    out=bytearray()
    if any(k not in schema for k in value):raise ValueError('unknown field')
    for key in sorted(value):
        item=value[key]
        if not item:continue
        if schema[key]=='int':out+=varint(key<<3)+varint(item)
        else:
            raw=item if schema[key]=='bytes' else item.encode('utf-8');out+=varint((key<<3)|2)+varint(len(raw))+raw
    if not 0<len(out)<=MAX_FRAME:raise ValueError('frame limit')
    return bytes(out)
def decode(data,schema):
    value={};offset=0
    while offset<len(data):
        tag,offset=number(data,offset);key=tag>>3
        if key not in schema or key in value:raise ValueError('unknown or duplicate field')
        if schema[key]=='int':
            if tag&7:raise ValueError('wrong wire type')
            item,offset=number(data,offset)
        else:
            if tag&7!=2:raise ValueError('wrong wire type')
            size,offset=number(data,offset)
            if size>MAX_FRAME or offset+size>len(data):raise ValueError('field limit')
            item=data[offset:offset+size] if schema[key]=='bytes' else data[offset:offset+size].decode('utf-8');offset+=size
        value[key]=item
    if encode(value,schema)!=data:raise ValueError('noncanonical message')
    return value
def read(stream,schema):
    header=stream.read(4)
    if len(header)!=4:raise ValueError('missing frame')
    size=struct.unpack('!I',header)[0]
    if not 0<size<=MAX_FRAME:raise ValueError('frame limit')
    data=bytearray()
    while len(data)<size:
        block=stream.read(size-len(data))
        if not block:raise ValueError('truncated frame')
        data+=block
    return decode(bytes(data),schema)
def write(stream,value,schema):
    data=encode(value,schema);stream.write(struct.pack('!I',len(data))+data);stream.flush()
